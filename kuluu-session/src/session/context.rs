//! State of one map connection, shared by the zone-in drain, the keepalive loop and the packet
//! handlers.

use super::*;

/// The race data of one map connection: a zone change or a disconnect drops the
/// scope, which clears the data.
pub(super) struct ChocoboRaceScope(pub(super) Option<ffxi_event::ChocoboRaceData>);

impl ChocoboRaceScope {
    /// Take s2c 0x069. It fills the race data that a race scene's 0xBF reads,
    /// and the event VM steps after the whole datagram, so it sees the set.
    pub(super) fn take(&self, sub: &framing::SubPacket<'_>) -> bool {
        if sub.opcode != ffxi_proto::map::s2c::CHOCOBO_RACING {
            return false;
        }
        if let Err(e) = self.apply(sub.data) {
            warn_decode_err(sub.opcode, e);
        }
        true
    }

    /// Apply one s2c 0x069 body. A host without a provider ignores it.
    fn apply(&self, body: &[u8]) -> Result<(), decode::DecodeError> {
        use decode::ChocoboRacing;
        let Some(data) = &self.0 else {
            return Ok(());
        };
        match ChocoboRacing::decode(body)? {
            ChocoboRacing::Params(params) => data.set_params(params),
            ChocoboRacing::Chocobos { index, data: bytes } => data.copy_chocobos(index, bytes),
            ChocoboRacing::Sections { index, data: bytes } => data.copy_sections(index, bytes),
            ChocoboRacing::Result { data: bytes } => data.copy_result(bytes),
            ChocoboRacing::Complete => data.complete(),
        }
        Ok(())
    }
}

impl Drop for ChocoboRaceScope {
    fn drop(&mut self) {
        if let Some(data) = &self.0 {
            data.clear();
        }
    }
}

/// Everything the s2c handlers read or write during one map connection.
///
/// `run_map_session` builds it when the connection opens. The zone-in drain and the keepalive
/// loop then borrow it in turn. A zone change or a disconnect ends the connection and drops the
/// whole context, so no cache outlives one zone.
/// The main job of the last s2c 0x061, 0 before the first one. It outlives a map connection,
/// so a zone-in reads the job the character had in the zone before.
pub(super) type ClistatusMainJob = std::sync::Arc<std::sync::atomic::AtomicU8>;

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
    /// The character's own animation byte as the server last sent it
    /// (see `track_self_server_status`).
    pub(super) self_server_status: u8,
    /// The charm flag and costume of the own character from the last s2c 0x037.
    pub(super) self_charmed: bool,
    pub(super) self_costume: bool,
    pub(super) pending_event_end: Vec<(u32, u16, u16)>,
    /// Shells reported equipped by s2c 0x0E0 whose message the client has not
    /// requested yet, as (inventory index, equipped as No.2). The drain appends
    /// their c2s 0x0E1 to the GAMEOK datagram; the keepalive loop sends them
    /// after the datagram that reported them.
    pub(super) pending_linkshell_requests: Vec<(u8, bool)>,
    /// Indices of actors a partial s2c 0x00E named that the table does not hold. Each gets one
    /// c2s 0x016 on the next periodic datagram.
    pub(super) pending_actor_requests: std::collections::BTreeSet<u16>,
    pub(super) actor_sync: super::actor_sync::ActorSync,
    pub(super) unity_requests: super::unity_requests::UnityRequests,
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
    pub(super) main_job: ClistatusMainJob,
    /// The songs of the zone's music slots, handed to the event session the keepalive loop starts.
    pub(super) zone_songs: crate::zone_songs::ZoneSongs,
    /// A c2s 0x05A went out and its s2c 0x05E has not arrived. A 0x05E outside that wait is
    /// dropped (docs/charts/hud-region-info.md).
    pub(super) conquest_awaiting: bool,
    /// The zone-entry chat lines held when InZone was claimed before the
    /// 0x00A LOGIN zone id arrived; the login handler emits them.
    pub(super) deferred_zone_lines: Option<DeferredZoneLines>,
    pub(super) self_pos: Position,
    pub(super) self_pos_seeded: bool,
    pub(super) npc_name_resolver: NpcNameResolver,
    pub(super) emote_text_resolver: EmoteTextResolver,
    pub(super) sysmes_resolver: treasure::SysMesResolver,
    pub(super) mes_basic_resolver: MesBasicResolver,
    pub(super) own_monster: OwnMonster,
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
    /// The music player the host's renderer publishes; each event VM reads it.
    pub(super) music: ffxi_event::MusicReadout,
    /// The zone collision the host's renderer publishes; each event VM grounds on it.
    pub(super) event_ground: crate::event_ground::EventGroundSlot,
    /// The host's style lock record, which the zone-in burst sends.
    pub(super) style_lock: crate::style_lock_record::StyleLockRecord,
    /// The job master display flag, which the zone-in burst sends and
    /// `/jobmasterdisp` writes.
    pub(super) job_mastery: crate::job_mastery_record::JobMasteryRecord,
    /// The host's Background Aspect Ratio step; each event VM reads it.
    pub(super) background_aspect: crate::background_aspect_record::BackgroundAspectRecord,
    /// The work store the character's events share across zone changes.
    pub(super) event_work: ffxi_event::EventWork,
    pub(super) emote_files: crate::event_dialog::EmoteFiles,
    /// The host's chocobo race data, which s2c 0x069 fills. `None` in a host
    /// without a provider.
    pub(super) chocobo_race: ChocoboRaceScope,
    /// The proposer `/vote` names; dropped with the context.
    pub(super) party_poll: super::party_poll::PartyPollState,
    pub(super) blacklisted: super::blacklisted_names::BlacklistedNames,
    /// Whether a Wide Scan list has started and not ended (s2c 0x0F6 states 1 and 2).
    pub(super) widescan_listing: bool,
    /// Party-table records that still wait for a name.
    pub(super) party_names: super::party_names::PartyNames,
    /// Who collects the treasure of the own party.
    pub(super) party_loot: super::party_loot::PartyLoot,
    /// How many times this session asked for the linkshell message level.
    pub(super) linkshell_level_asks: u16,
    /// Openings of the support request window reported on this connection.
    pub(super) support_openings: u16,
    /// Support reports sent on this connection.
    pub(super) support_calls: u8,
    pub(super) gm_answer: super::help_desk::GmAnswerParts,
    /// Chain lines that wait for the viewer to report their effect.
    pub(super) chain_lines: super::chain_lines::ChainLines,
}

impl MapConnectionContext {
    /// Holds a zone line of the zone-in drain until the keepalive loop can print it. A line whose
    /// speaker is not loaded now is dropped, even when the speaker loads later in the drain:
    /// docs/event-window-zone-line-gates-static-implement-d433-w154-20261226.json.
    pub(super) fn hold_zone_line(&mut self, opcode: u16, body: &[u8]) {
        if zone_line_speaker_absent(opcode, body, &self.kind_cache) {
            return;
        }
        if self.flood_zone_messages.len() >= FLOOD_ZONE_MESSAGE_MAX {
            tracing::warn!(
                opcode = format!("{opcode:#05X}"),
                "zone-message flood buffer full; dropping zone message"
            );
            return;
        }
        self.flood_zone_messages.push((opcode, body.to_vec()));
    }

    /// The loaded NPC that stands in the Mog House as its Moogle.
    pub(super) fn house_moogle_id(&self) -> Option<u32> {
        self.kind_cache
            .iter()
            .filter(|(_, cached)| cached.kind == crate::state::EntityKind::Npc)
            .map(|(&id, _)| id)
            .filter(|id| {
                self.name_cache
                    .get(id)
                    .is_some_and(|name| name == crate::local_menu::MOG_MENU_NPC_NAME)
            })
            .min()
    }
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
            self_server_status: ffxi_proto::decode::animation::NONE,
            self_charmed: false,
            self_costume: false,
            pending_event_end: Vec::new(),
            pending_linkshell_requests: Vec::new(),
            pending_actor_requests: Default::default(),
            actor_sync: Default::default(),
            unity_requests: Default::default(),
            cutscene: Default::default(),
            self_act_index: None,
            name_cache: Default::default(),
            target_cache: Default::default(),
            kind_cache: Default::default(),
            claim_cache: Default::default(),
            name_miss_dedup: Default::default(),
            current_zone_id: 0,
            current_zone_sub_no: None,
            main_job: Default::default(),
            zone_songs: Default::default(),
            conquest_awaiting: false,
            deferred_zone_lines: None,
            self_pos: Position::default(),
            self_pos_seeded: false,
            npc_name_resolver: NpcNameResolver::new(None),
            emote_text_resolver: EmoteTextResolver::new(None),
            sysmes_resolver: treasure::SysMesResolver::new(None),
            mes_basic_resolver: MesBasicResolver::new(None),
            own_monster: OwnMonster::new(None),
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
            music: Default::default(),
            event_ground: Default::default(),
            style_lock: Default::default(),
            job_mastery: Default::default(),
            background_aspect: Default::default(),
            event_work: Default::default(),
            emote_files: Default::default(),
            chocobo_race: ChocoboRaceScope(None),
            party_poll: Default::default(),
            blacklisted: Default::default(),
            widescan_listing: false,
            party_names: Default::default(),
            party_loot: Default::default(),
            linkshell_level_asks: 0,
            support_openings: 0,
            support_calls: 0,
            gm_answer: Default::default(),
            chain_lines: Default::default(),
            event_tx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_0x069_set_reads_until_the_connection_scope_drops() {
        let data = ffxi_event::ChocoboRaceData::default();
        let scope = ChocoboRaceScope(Some(data.clone()));
        let mut params = vec![0; 196];
        params[..8].copy_from_slice(&[1, 0, 8, 0, 8, 0, 0, 0]);
        let mut end = vec![0; 196];
        end[0] = 5;
        scope.apply(&params).unwrap();
        assert_eq!(data.race_param(0), 0);
        scope.apply(&end).unwrap();
        assert_eq!(data.race_param(0), 8);
        assert!(scope.apply(&params[..2]).is_err());
        assert_eq!(data.race_param(0), 8);
        drop(scope);
        assert_eq!(data.race_param(0), 0);
    }
}
