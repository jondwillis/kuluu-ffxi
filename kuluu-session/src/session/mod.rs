#![deny(unused_must_use)]

use crate::blue_magic_sources::BlueMagicReceiptScope;
use crate::chat_sources::ChatReceiptScope;

pub(crate) mod event_transport;
use crate::event_bus::EventSender;
use anyhow::{anyhow, Context, Result};
use ffxi_proto::{decode, framing};
use tokio::sync::mpsc;

use crate::auth_client::AuthClient;
use crate::event_dialog::{EmoteFiles, EventTrigger};
use crate::lobby_client::LobbyClient;
use crate::map_client::{self, BootstrapArgs, MapClient};
use crate::state::{
    AgentCommand, AgentEvent, BlowfishStatus, ChatChannel, ChatLine, ChatSpan, ChatSpanKind,
    Diagnostics, Entity, EntityKind, HealMode, InventoryUpdate, ItemSlot, Position, ShopItem,
    ShopState, Stage, Vec3,
};
use ffxi_dat::sysmes::{self, MesBasicDat};

mod ability_list;
mod actor_sync;
mod ballista;
mod battle_log_mode;
mod battle_text;
mod blacklisted_names;
mod chain_lines;
pub(crate) use battle_log_mode::{DefeatTags, PartyRoster};
pub(crate) use battle_text::install_spell_names;
use battle_text::*;
pub use battle_text::{decode_battle2_header, unrendered_battle_message_count, Battle2Header};
#[cfg(test)]
pub(crate) use battle_text::{
    MesBasicTables, MSG_BASIC_ALREADY_CLAIMED, MSG_BASIC_CANNOT_ATTACK_TARGET,
    MSG_BASIC_CANNOT_ON_THAT_TARGET, MSG_BASIC_TOO_FAR_AWAY, MSG_BASIC_WAIT_LONGER,
};
mod codec;
mod combine;
mod context;
mod equipset;
mod handlers;
mod help_desk;
mod inbound_services;
mod keepalive;
use context::MapConnectionContext;
use keepalive::keepalive_loop;
mod combat_popups;
mod guild_shop;
mod job_choice;
mod job_lock_off;
mod key_items;
pub(crate) mod level_up_hold;
mod linkshell_level;
mod moogle_hold;
mod party_loot;
mod party_names;
mod party_poll;
pub(crate) mod rest_send_gate;
mod send_cadence;
mod spell_recasts;
mod status_query;
mod synthesis;
mod trailing_request;
mod treasure;
mod unity_requests;
pub use rest_send_gate::interval_passed;
use spell_recasts::{ReceivedSpellRecasts, SpellMetadata};

pub(crate) use codec::*;
pub use codec::{
    build_subpacket_action, build_subpacket_auc_ask_commit, build_subpacket_auc_bid,
    build_subpacket_auc_info, build_subpacket_auc_lot_cancel, build_subpacket_auc_lot_check,
    build_subpacket_auc_lot_in, build_subpacket_auc_work_check, build_subpacket_bazaar_buy,
    build_subpacket_bazaar_close, build_subpacket_bazaar_exit, build_subpacket_bazaar_itemset,
    build_subpacket_bazaar_list, build_subpacket_bazaar_message, build_subpacket_bazaar_open,
    build_subpacket_buffcancel, build_subpacket_camp, build_subpacket_config_flags,
    build_subpacket_dice, build_subpacket_emote_list_req, build_subpacket_equip_inspect,
    build_subpacket_equip_set, build_subpacket_fishing, build_subpacket_gardening,
    build_subpacket_guild_buy, build_subpacket_guild_list_req, build_subpacket_guild_sell,
    build_subpacket_house_open, build_subpacket_house_remodel, build_subpacket_item_move,
    build_subpacket_item_search, build_subpacket_item_stack, build_subpacket_item_use,
    build_subpacket_job_mastery_display, build_subpacket_job_mastery_zone_entry,
    build_subpacket_layout_end, build_subpacket_layout_place, build_subpacket_layout_remove,
    build_subpacket_mannequin_dress, build_subpacket_map_markers_req, build_subpacket_motion,
    build_subpacket_myroom_job, build_subpacket_pbx, build_subpacket_recipe,
    build_subpacket_remove_objective, build_subpacket_reqlogout, build_subpacket_reqsubmapnum,
    build_subpacket_roe_request, build_subpacket_search_comment, build_subpacket_shop_buy,
    build_subpacket_shop_sell_req, build_subpacket_shop_sell_set, build_subpacket_sit,
    build_subpacket_style_lock, build_subpacket_tracking_end, build_subpacket_tracking_list,
    build_subpacket_tracking_start, build_subpacket_world_pass, log_action_sent,
};
pub(crate) use combine::*;
use equipset::*;
use party_poll::*;
use status_query::*;

struct NpcNameResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    current: Option<ffxi_dat::NpcNameTable>,
    /// `ZoneSubNo` overlay of the current zone: its name list replaces the zone's own.
    overlay: Option<(u16, u16)>,
}

impl NpcNameResolver {
    fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self {
            root,
            current: None,
            overlay: None,
        }
    }

    /// Select the name list of an instance zone-in. A `ZoneSubNo` in the overlay range
    /// replaces the zone's own list; anything else restores it.
    fn set_zone_sub_no(&mut self, zone: u16, zone_sub_no: Option<u16>) {
        let overlay = zone_sub_no
            .filter(|n| ffxi_dat::npc_names::overlay_npc_list_file_id(*n).is_some())
            .map(|n| (zone, n));
        if overlay != self.overlay {
            self.overlay = overlay;
            self.current = None;
        }
    }

    fn table_for(&mut self, npc_id: u32) -> Option<&ffxi_dat::NpcNameTable> {
        let (zone, _slot) = ffxi_dat::split_id(npc_id)?;

        let zone_matches = self.current.as_ref().is_some_and(|t| t.zone_id() == zone);
        if !zone_matches {
            let root = self.root.as_ref()?;
            let opened = match self.overlay {
                Some((overlay_zone, sub_no)) if overlay_zone == zone => {
                    ffxi_dat::NpcNameTable::open_overlay(root, zone, sub_no)
                }
                _ => ffxi_dat::NpcNameTable::open(root, zone),
            };
            self.current = match opened {
                Ok(table) => Some(table),
                Err(err) => {
                    tracing::debug!(zone, error = %err, "no NPC-name DAT for zone");
                    None
                }
            };
        }
        self.current.as_ref()
    }

    fn lookup(&mut self, npc_id: u32) -> Option<&str> {
        self.table_for(npc_id)?.lookup_by_id(npc_id)
    }

    /// Display name for a static actor (rule E): the zone NPC-list record with
    /// the actor's embedded id, an empty record name as is, or `NPC` when no
    /// record carries the id. The reference re-resolves it on every accepted
    /// 0x00E, so a rule-D rename reverts when a later update lacks the marker.
    fn static_name(&mut self, npc_id: u32) -> String {
        self.table_for(npc_id)
            .and_then(|table| table.lookup_record_by_id(npc_id))
            .unwrap_or_else(|| "NPC".to_string())
    }

    /// The zone list's name for a Wide Scan entry, `None` when no record
    /// matches or the zone has no list.
    fn wide_scan_name(&mut self, zone: u16, act_index: u16) -> Option<String> {
        self.table_for(ffxi_dat::compose_id(zone, act_index))?
            .lookup_by_wide_scan_index(act_index)
    }

    /// Gives every NPC the zone's name list covers its identity and name
    /// before the server sends it. The reference names an event speaker
    /// from that list when no update for the NPC has arrived. A later
    /// server update overwrites both entries.
    fn seed_zone(
        &mut self,
        zone: u16,
        target_cache: &mut std::collections::HashMap<u16, u32>,
        name_cache: &mut std::collections::HashMap<u32, String>,
    ) {
        for slot in 1..=0x0FFF_u16 {
            let id = ffxi_dat::compose_id(zone, slot);
            if let Some(name) = self.lookup(id) {
                let name = entity_display_name(name);
                target_cache.insert(slot, id);
                name_cache.insert(id, name);
            }
        }
    }
}

/// Lazy loader for the canned-emote chat-text DialogTable (ROM/27/70); when
/// the install lacks it, emote chat degrades to a name-only line.
struct EmoteTextResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<ffxi_dat::dmsg::EmoteTextDat>>,
    notices: Option<ffxi_dat::MenuTextTable>,
}

impl EmoteTextResolver {
    fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self {
            root,
            table: None,
            notices: None,
        }
    }

    /// The install's notice "Failed to execute command.", None without the table.
    fn command_failed(&mut self) -> Option<String> {
        const COMMAND_FAILED: u16 = 102;
        let root = self.root.as_ref();
        self.notices
            .get_or_insert_with(|| {
                root.map(|r| {
                    ffxi_dat::MenuTextTable::open_from_root(
                        r,
                        ffxi_dat::menu_text::NOTICE_MESSAGE_FILE_ID,
                    )
                })
                .unwrap_or_default()
            })
            .get(COMMAND_FAILED)
            .map(str::to_owned)
    }

    fn table(&mut self) -> Option<&ffxi_dat::dmsg::EmoteTextDat> {
        let root = self.root.as_ref();
        self.table
            .get_or_insert_with(|| {
                let loaded = root.and_then(|r| ffxi_dat::dmsg::EmoteTextDat::open(r));
                if loaded.is_none() {
                    tracing::info!(
                        "emote text DAT (ROM/27/70) unavailable — emote chat lines degrade to name-only"
                    );
                }
                loaded
            })
            .as_ref()
    }
}

#[derive(Clone, Debug)]
pub enum CharSelection {
    Id(u32),
    Name(String),
}

/// Self Mog House / job state the send loop needs synchronously for the local
/// menus (the folded `SessionState` lives in another task).
#[derive(Debug, Default, Clone)]
struct SelfMogState {
    myroom: Option<crate::state::MyRoomInfo>,
    mog_zone_flag: bool,
    /// Decoded `LoginState == MYROOM` from the last 0x00A. Kept separate from
    /// `myroom`: a MYROOM login with the `MYROOM_NONE` sentinel or the
    /// `MYROOM_FERETORY` alias still spawns at the forced origin and must skip
    /// the zoneline seed repair, but the area line names the zone, not a floor.
    in_myroom: bool,
    mh_2f_unlocked: Option<bool>,
    /// The 0x067 self-sync names an owner: true in another character's house.
    mh_guest: Option<bool>,
    job_info: Option<crate::state::JobInfoState>,
    /// Home nation from the last s2c 0x061.
    nation: Option<u8>,
    /// The player's own house is open to visitors: the 0x067 self-sync byte, or
    /// the request sent since.
    house_open: bool,
    /// The item number in each occupied slot, by (container, slot), from
    /// s2c 0x01F and 0x020. The item search answer reads it.
    held_items: std::collections::BTreeMap<(u8, u8), u16>,
    /// Cutscene embedded in the last 0x00A LOGIN ([`decode::ZoneInEvent`]);
    /// consumed by the keepalive loop, which must answer it with 0x05B.
    zone_in_event: Option<decode::ZoneInEvent>,
    /// Actor indexes of the King NPCs seen since the last 0x00A.
    zone_in_king_npcs: std::collections::BTreeSet<u16>,
    /// The King NPC count that the viewer's fade-in waits for. Zero after a 0x00A with a
    /// zone-in event, whose script owns the fade.
    arrival_send_count: u16,
    /// Event triggers (0x032/0x033/0x034) that arrived during the zone-in
    /// bootstrap, before the event VM runs. The keepalive loop begins them in
    /// arrival order, as it does triggers that arrive later.
    zone_in_triggers: Vec<EventTrigger>,
    /// Last-received (GetItemFlag, LookItemFlag) per key-item table from s2c
    /// 0x055; the c2s 0x064 mark-seen reply must carry the table's full
    /// updated LookItemFlag bitset.
    key_item_tables: [KeyItemTableFlags; decode::ScenarioItem::TABLE_COUNT],
}

impl SelfMogState {
    /// Whether the last s2c 0x055 of its table lists `id` as owned.
    fn owns_key_item(&self, id: u16) -> bool {
        let per_table = decode::ScenarioItem::WORDS * u32::BITS as usize;
        let id = usize::from(id);
        let (table, bit) = (id / per_table, id % per_table);
        self.key_item_tables.get(table).is_some_and(|flags| {
            flags.get_flags[bit / u32::BITS as usize] & (1 << (bit % u32::BITS as usize)) != 0
        })
    }

    /// Opens the Mog Menu with its rows set from this state. Both openers,
    /// s2c 0x02E and `AgentCommand::OpenMogMenu`, call this.
    fn open_mog_menu(
        &self,
        local_menu: &mut crate::local_menu::LocalMenuSession,
        zone_id: u16,
    ) -> crate::state::DialogState {
        local_menu.set_nomad(self.myroom.is_none());
        local_menu.set_house(
            kuluu_snapshot::mog_house_is_home(Some(zone_id), self.nation),
            self.house_open,
        );
        let on_second_floor = self
            .myroom
            .is_some_and(|room| room.sub_map == decode::ServerLoginMyroom::SUB_MAP_2F);
        local_menu.set_remodel(
            on_second_floor || self.mh_2f_unlocked == Some(true),
            self.owns_key_item(ffxi_proto::map::myroom_remodel::PATIO_KEY_ITEM),
        );
        local_menu.set_layout_floor(self.layout_floor());
        local_menu.open_mog_menu(self.job_info)
    }

    /// The floor of the room the Layout menus edit: 1 on the second floor.
    fn layout_floor(&self) -> u8 {
        self.myroom.map_or(0, |room| {
            u8::from(room.sub_map == decode::ServerLoginMyroom::SUB_MAP_2F)
        })
    }

    /// A zone-in event is known but the event VM has not begun it yet. The
    /// server already holds the player in the event, so requests it drops
    /// while InEvent wait as they do for an open event.
    fn zone_in_event_queued(&self) -> bool {
        self.zone_in_event.is_some() || !self.zone_in_triggers.is_empty()
    }

    fn hold(&mut self, container: u8, slot: u8, item: u16) {
        if item == 0 {
            self.held_items.remove(&(container, slot));
        } else {
            self.held_items.insert((container, slot), item);
        }
    }

    /// The containers with one or more of the item, in container order.
    /// Slot 0 of the inventory is the gil record, which is not an item.
    fn containers_holding(&self, item: u16) -> Vec<u8> {
        let mut containers: Vec<u8> = self
            .held_items
            .iter()
            .filter(|(&(container, slot), &held)| {
                held == item && item != 0 && (container, slot) != (0, 0)
            })
            .map(|(&(container, _), _)| container)
            .collect();
        containers.dedup();
        containers
    }
}

/// System table entry of the item search line for a container. The
/// temporary items have no entry.
fn item_search_container_message(container: u8) -> Option<u16> {
    use ffxi_proto::map::container::*;
    Some(match container {
        LOC_INVENTORY => 276,
        LOC_MOGSAFE => 277,
        LOC_STORAGE => 278,
        LOC_MOGLOCKER => 279,
        LOC_MOGSATCHEL => 280,
        LOC_MOGSACK => 281,
        LOC_MOGCASE => 282,
        LOC_WARDROBE => 283,
        LOC_MOGSAFE2 => 292,
        LOC_WARDROBE2..=LOC_WARDROBE4 => 303 + u16::from(container - LOC_WARDROBE2),
        LOC_WARDROBE5..=LOC_WARDROBE8 => 319 + u16::from(container - LOC_WARDROBE5),
        LOC_RECYCLEBIN => 323,
        _ => return None,
    })
}

/// "Instances of <item> were found in the following systems:"
const ITEM_SEARCH_FOUND_MESSAGE: u16 = 284;
/// "No instances of that item were found."
const ITEM_SEARCH_NONE_MESSAGE: u16 = 285;

/// The lines the reference printed for an item search answer: the refusal
/// for no item or an item the player does not hold, else the heading and the
/// container's line (docs/action-shorthand-observations.json). An item in
/// two or more containers is unobserved; each container takes one line here,
/// in container order.
fn item_search_lines(
    sysmes: &mut treasure::SysMesResolver,
    containers: &[u8],
    item: u16,
    player_name: &str,
) -> Vec<ChatLine> {
    let mut message = |message_id: u16, para: u32| {
        sysmes
            .system_message(
                &decode::SystemMessage {
                    para,
                    para2: 0,
                    message_id,
                },
                player_name,
            )
            .unwrap_or_default()
    };
    let entries: Vec<u16> = containers
        .iter()
        .filter_map(|&c| item_search_container_message(c))
        .collect();
    if entries.is_empty() {
        return message(ITEM_SEARCH_NONE_MESSAGE, 0);
    }
    let mut lines = message(ITEM_SEARCH_FOUND_MESSAGE, u32::from(item));
    for entry in entries {
        lines.extend(message(entry, 0));
    }
    lines
}

/// The open NPC shop window. It opens on s2c 0x03E, accumulates s2c 0x03C
/// pages, pops back to its Buy/Sell picker on s2c 0x040 (`ShopState::list_reset`)
/// while keeping its rows, and closes on a client decision or a zone change.
#[derive(Debug, Default)]
struct ShopSession {
    open: Option<ShopState>,

    /// Entity the last c2s 0x01A Talk went to. LSB's shop scripts run off that
    /// trigger (vendor/server/scripts/globals/shop.lua `showText` then
    /// `sendMenu`), so it names the vendor the SHOP_OPEN belongs to.
    last_talk_target: u32,

    pending_sell: Option<PendingShopAppraisal>,
}

#[derive(Debug, Clone, Copy)]
struct PendingShopAppraisal {
    item_no: u16,
    quantity: u32,
    item_index: u8,
}

impl ShopSession {
    fn retire_appraisals(&mut self) {
        self.pending_sell = None;
        if let Some(open) = self.open.as_mut() {
            open.pending_sale = None;
        }
    }

    // vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp GP_SERV_COMMAND_SHOP_SELL
    // echoes only the slot and unit price; quantity belongs to the latest request.
    fn appraisal_request(&self, item_index: u8) -> Option<PendingShopAppraisal> {
        self.pending_sell
            .filter(|request| request.item_index == item_index)
    }

    fn close(&mut self, event_tx: &EventSender) {
        self.pending_sell = None;
        if self.open.take().is_some() {
            let _ = event_tx.send(AgentEvent::ShopClosed);
        }
    }

    fn publish(&self, event_tx: &EventSender) {
        if let Some(shop) = self.open.as_ref() {
            let _ = event_tx.send(AgentEvent::ShopUpdated { shop: shop.clone() });
        }
    }
}

/// `received` gates c2s 0x064: before this table's 0x055 arrives the local
/// flags are default-zeroed, and marking seen against them would tell the
/// server (and local state) the table is empty.
#[derive(Debug, Default, Clone, Copy)]
struct KeyItemTableFlags {
    received: bool,
    get_flags: [u32; decode::ScenarioItem::WORDS],
    look_flags: [u32; decode::ScenarioItem::WORDS],
}

#[derive(Debug)]
enum MapOutcome {
    Disconnected,

    Reconnect {
        new_addr: std::net::SocketAddr,
        via_zoneline: Option<u32>,
        /// Set by a fading Mog House exit or floor change; see
        /// [`keepalive::login_pause`].
        exit_login_at: Option<std::time::Instant>,
    },
}

#[derive(Clone, Debug)]
pub struct Config {
    pub server: String,
    pub map_host_override: Option<String>,
    pub auth_port: u16,
    pub data_port: u16,
    pub view_port: u16,
    /// Search-server port on `server` (auction browse and history).
    pub search_port: u16,
    pub user: String,
    pub password: String,
    pub char_selection: CharSelection,

    pub initial_state: Option<InitialState>,

    /// A session the PlayOnline Viewer handed off; when set, no auth server is
    /// contacted and `user`/`password` only label the session.
    pub playonline_session: Option<crate::auth_client::AuthSession>,

    pub event_end: EventEndPolicy,

    pub dat_root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,

    /// The Casting Time pane readout that event scripts read (0xB4 case 9).
    /// The host's gauge publishes into it; a host without a gauge keeps the
    /// default, which reads as a closed pane.
    pub casting_time: ffxi_event::CastingTimeReadout,

    /// The music player that event scripts read (0x5C, 0x9A). The host's music
    /// owner publishes into it; a host without one keeps the default, and its
    /// events do not wait for a song to load.
    pub music: ffxi_event::MusicReadout,

    /// The zone collision that running events ground their actors on. The host's
    /// renderer publishes into it.
    pub event_ground: crate::event_ground::EventGroundSlot,

    /// The style lock state the zone-in burst sends. The host seeds and updates
    /// it; a host without one keeps it empty and sends no request.
    pub style_lock: crate::style_lock_record::StyleLockRecord,

    /// The job master display flag the zone-in burst sends. The host seeds it
    /// from its saved state; a host without one keeps it empty, which is on.
    pub job_mastery: crate::job_mastery_record::JobMasteryRecord,

    /// The Background Aspect Ratio step that event scripts read (0xDA). The
    /// host publishes into it; a host without a window keeps it empty.
    pub background_aspect: crate::background_aspect_record::BackgroundAspectRecord,

    /// The race data that s2c 0x069 fills and event scripts read (0xBF). `None`
    /// drops the packet, and every script read writes 0.
    pub chocobo_race_data: Option<ffxi_event::ChocoboRaceData>,
}

/// Who may send the 0x05B that ends a server event the client has not ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventEndPolicy {
    /// No player plays events, so the session ends each one as soon as no
    /// dialog holds it. Headless agents and live tests use this.
    Immediate,
    /// Only the event player or an explicit command ends an event. The
    /// reference keeps an unplayed event open indefinitely, with no log line
    /// (kuluu-next-t6c4.1), so the baseline profile uses this.
    PlayerDriven,
    /// As [`Self::PlayerDriven`], plus the developer release: a grace timer
    /// and walking away from the event also end it, with a client line.
    PlayerDrivenWithDevRelease,
}

impl EventEndPolicy {
    fn player_driven(self) -> bool {
        self != Self::Immediate
    }

    fn dev_release(self) -> bool {
        self == Self::PlayerDrivenWithDevRelease
    }
}

#[derive(Clone, Debug)]
pub struct InitialState {
    pub auth: crate::auth_client::AuthSession,
    pub handoff: crate::lobby_client::MapHandoff,
}

pub async fn run(
    cfg: Config,
    mut cmd_rx: mpsc::Receiver<AgentCommand>,
    event_tx: EventSender,
) -> Result<()> {
    let auth = AuthClient::new(cfg.server.clone(), cfg.auth_port);
    let cert_sha256 = auth.verifier.fingerprint_hex();

    let (auth_session, handoff, resolved_char_id) = match cfg.initial_state.clone() {
        Some(state) => {
            let char_id = match &cfg.char_selection {
                CharSelection::Id(id) => *id,
                CharSelection::Name(_) => state.handoff.char_id,
            };
            (state.auth, state.handoff, char_id)
        }
        None => {
            emit_stage(&event_tx, Stage::Authenticating);
            let auth_session = match cfg.playonline_session.clone() {
                Some(session) => session,
                None => {
                    auth.ensure_account(&cfg.user, &cfg.password).await.ok();
                    auth.login(&cfg.user, &cfg.password)
                        .await
                        .context("auth login")?
                }
            };

            emit_stage(&event_tx, Stage::LobbyHandshake);
            let lobby = LobbyClient::new(cfg.server.clone(), cfg.data_port, cfg.view_port);
            let mut key3 = [0u8; 20];
            for (i, b) in key3.iter_mut().enumerate() {
                *b = ((i as u8).wrapping_mul(KEY3_SEED_MULTIPLIER)) ^ KEY3_SEED_XOR;
            }
            let (char_id, handoff) = match &cfg.char_selection {
                CharSelection::Id(cid) => {
                    let handoff = lobby
                        .handshake(&auth_session, *cid, 0, key3)
                        .await
                        .context("lobby handshake")?;
                    (*cid, handoff)
                }
                CharSelection::Name(name) => {
                    let (char_id, handoff) = lobby
                        .handshake_by_name(&auth_session, name, key3)
                        .await
                        .context("lobby handshake by name")?;
                    (char_id, handoff)
                }
            };
            (auth_session, handoff, char_id)
        }
    };

    let lobby_ip = format!(
        "{}.{}.{}.{}",
        handoff.server_ip & IPV4_OCTET_MASK,
        (handoff.server_ip >> 8) & IPV4_OCTET_MASK,
        (handoff.server_ip >> 16) & IPV4_OCTET_MASK,
        (handoff.server_ip >> 24) & IPV4_OCTET_MASK,
    );
    let server_addr: std::net::SocketAddr = match cfg.map_host_override.as_deref() {
        Some(host) => tokio::net::lookup_host((host, handoff.server_port))
            .await
            .context("resolving map_host_override")?
            .next()
            .ok_or_else(|| anyhow!("no addresses for {host}"))?,
        None => format!("{lobby_ip}:{}", handoff.server_port)
            .parse()
            .context("parsing map server address from lobby")?,
    };

    let char_name_for_bootstrap = match &cfg.char_selection {
        CharSelection::Id(_) => &handoff.character_name,
        CharSelection::Name(n) => n,
    };
    let bootstrap = BootstrapArgs {
        char_id: resolved_char_id,
        char_name: char_name_for_bootstrap,
        account_name: &cfg.user,
        ticket: auth_session.session_hash,
        version: 0,
        platform: *b"PC\0\0",
        cli_lang: 0,
    };

    let mut current_seed = handoff.session_key_seed;
    let mut iteration: u32 = 0;

    // The spell DAT (ROM/118/114.DAT) and FFXiMain.dll are zone-invariant: load
    // them once off the runtime instead of re-reading them on every zone change
    // inside the loop, where a read holds up the keepalives.
    let (spell_table, spell_metadata, emote_files) = match cfg.dat_root.clone() {
        Some(root) => tokio::task::spawn_blocking(move || {
            let legacy =
                std::sync::Arc::new(ffxi_dat::spell_info::SpellTable::open_from_root(&root));
            (
                Some(legacy),
                SpellMetadata::open(&root),
                EmoteFiles::open(&root),
            )
        })
        .await
        .unwrap_or((None, SpellMetadata::Missing, EmoteFiles::default())),
        None => (None, SpellMetadata::Missing, EmoteFiles::default()),
    };

    let mut pending_key_items_seen = key_items::PendingKeyItemsSeen::new(resolved_char_id);
    let mut chat_receipts = ChatReceiptScope::new(true);
    let mut spawn_fallback: Option<Vec3> = None;
    let event_work = ffxi_event::EventWork::default();
    let main_job = context::ClistatusMainJob::default();
    emit_stage(&event_tx, Stage::MapBootstrap);
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let mut map = MapClient::connect(server_addr, current_seed).await?;
    loop {
        iteration += 1;
        let outcome = run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: cert_sha256.clone(),
                iteration,
                world_name: &handoff.world_name,
                login: handoff.login,
                spawn_fallback: spawn_fallback.take(),
                event_tx: &event_tx,
                spell_table: spell_table.clone(),
                spell_metadata: spell_metadata.clone(),
                event_work: event_work.clone(),
                main_job: main_job.clone(),
                emote_files: emote_files.clone(),
            },
            &mut map,
            &mut cmd_rx,
            &mut pending_key_items_seen,
            &mut chat_receipts,
        )
        .await?;

        match outcome {
            MapOutcome::Disconnected => return Ok(()),
            MapOutcome::Reconnect {
                new_addr,
                via_zoneline,
                exit_login_at,
            } => {
                spawn_fallback = via_zoneline
                    .and_then(ffxi_zone::to_pos_for_line)
                    .map(|p| Vec3 {
                        x: p[0],
                        y: p[1],
                        z: p[2],
                    });
                let prev_status = BlowfishStatus::PendingZone;
                map_client::rotate_session_key_seed(&mut current_seed);
                let _ = event_tx.send(AgentEvent::KeyRotated {
                    previous_status: prev_status,
                });

                let target = match cfg.map_host_override.as_deref() {
                    Some(host) => tokio::net::lookup_host((host, new_addr.port()))
                        .await
                        .context("resolving map_host_override on reconnect")?
                        .next()
                        .ok_or_else(|| anyhow!("no addresses for {host} on reconnect"))?,
                    None => new_addr,
                };
                tracing::info!(
                    reconnect_addr = %target,
                    server_reported = %new_addr,
                    "reconnecting to new map server after zone change"
                );

                map.retarget(target, current_seed);
                emit_stage(&event_tx, Stage::Zoning);

                tokio::time::sleep(keepalive::login_pause(
                    exit_login_at,
                    std::time::Instant::now(),
                ))
                .await;
            }
        }
    }
}

/// The reference resends an unanswered login about every 2 s, 60 times
/// (reference observation, `docs/map-login-retry-observation-20261215.json`).
/// The login reply limit in `net_health` ends the wait after the last resend.
const LOGIN_RETRY_PERIOD: std::time::Duration = std::time::Duration::from_secs(2);
const LOGIN_RESENDS: u32 = 60;

/// What one map connection starts from.
struct MapSessionArgs<'a> {
    cfg: &'a Config,
    bootstrap: &'a BootstrapArgs<'a>,
    cert_sha256: Option<String>,
    iteration: u32,
    world_name: &'a str,
    login: crate::lobby_client::LoginMasks,
    spawn_fallback: Option<Vec3>,
    event_tx: &'a EventSender,
    spell_table: Option<std::sync::Arc<ffxi_dat::spell_info::SpellTable>>,
    spell_metadata: SpellMetadata,
    /// What the character's events leave for later ones, across zone changes.
    event_work: ffxi_event::EventWork,
    emote_files: EmoteFiles,
    main_job: context::ClistatusMainJob,
}

async fn run_map_session(
    args: MapSessionArgs<'_>,
    map: &mut MapClient,
    cmd_rx: &mut mpsc::Receiver<AgentCommand>,
    pending_key_items_seen: &mut key_items::PendingKeyItemsSeen,
    chat_receipts: &mut ChatReceiptScope,
) -> Result<MapOutcome> {
    let MapSessionArgs {
        cfg,
        bootstrap,
        cert_sha256,
        iteration,
        world_name,
        login,
        spawn_fallback,
        event_tx,
        spell_table,
        spell_metadata,
        event_work,
        emote_files,
        main_job,
    } = args;
    // The resend task owns every later copy of the login, as in the reference.
    map.send_bootstrap(bootstrap).await?;
    tracing::info!(iteration, "map login sent");
    map.start_login_retry(bootstrap, LOGIN_RETRY_PERIOD, LOGIN_RESENDS)?;

    if iteration == 1 {
        let _ = event_tx.send(AgentEvent::Connected {
            account_id: 0,
            char_id: bootstrap.char_id,
            character: bootstrap.char_name.to_string(),
            zone_id: 0,
        });
    }
    emit_stage(event_tx, Stage::Zoning);

    // Safety cap for the pre-GAMEOK drain (the self-seed normally lands well
    // before it). The post-send quiescence drains below are short by design:
    // each only needs to observe one s2c stamped AFTER the server accepted the
    // previous send so the next c2s carries a fresh ack — parse() drops any
    // non-LOGIN c2s whose ack != server_packet_id (vendor/server/src/map/
    // map_networking.cpp MapNetworking::parse), and that counter advances once per processed
    // c2s (:499) — never per s2c sent. Breaking on the fresh stamp instead of
    // waiting for socket idle keeps each inter-c2s gap to milliseconds; a full
    // 8 s cap drain in a busy zone would exceed LSB's 5 s link-dead window
    // (vendor/server/src/map/map_session_container.cpp MapSessionContainer::cleanupSessions) and mark us
    // disconnecting mid-zone-in.
    const FLOOD_DRAIN_CAP: std::time::Duration = std::time::Duration::from_secs(8);
    let flood_deadline = std::time::Instant::now() + FLOOD_DRAIN_CAP;
    let server_last_seq: u16 = 0;
    let total_subs = 0usize;
    let pending_event_end: Vec<(u32, u16, u16)> = Vec::new();
    let mut blue_magic_receipts = BlueMagicReceiptScope::new(iteration == 1);
    blue_magic_receipts.start(bootstrap.char_id, event_tx);
    let vana_clock = ServerVanaClock::default();
    // Scoped owner of everything an event script's cues change; see
    // `CutsceneScope`. Declared with the session so every exit path out of it
    // — including the bootstrap flood — releases through the same object.
    let cutscene = crate::event_dialog::CutsceneScope::default();
    let self_act_index: Option<u16> = None;
    let name_cache: std::collections::HashMap<u32, String> = Default::default();

    let npc_name_resolver = NpcNameResolver::new(cfg.dat_root.clone());
    let emote_text_resolver = EmoteTextResolver::new(cfg.dat_root.clone());
    let autotranslate_names = cfg
        .dat_root
        .as_deref()
        .map(ffxi_dat::autotranslate_names::InstalledNames::open_from_root)
        .unwrap_or_default();
    let area_names = crate::area_line::AreaNames::open(cfg.dat_root.as_ref());
    let sysmes_resolver = treasure::SysMesResolver::new(cfg.dat_root.clone());
    let mes_basic_resolver = MesBasicResolver::new(cfg.dat_root.clone());
    let own_monster = OwnMonster::new(cfg.dat_root.clone());
    let treasure_pool = treasure::TreasurePool::default();

    let name_miss_dedup: std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    > = Default::default();
    let current_zone_id: u16 = 0;

    let self_pos = Position::default();

    let self_pos_seeded = false;

    // Set by drain_zone_flood when ENTERZONE (s2c 0x008) lands inside a flood;
    // consumed by keepalive_loop to fire the post-GAMEOK handshake.
    // vendor/server/src/map/packets/s2c/0x008_enterzone.cpp
    let enterzone_seen = false;

    let flood_in_mog_house = false;

    let mog = SelfMogState::default();

    let flood_shop = ShopSession::default();
    let spell_recasts =
        ReceivedSpellRecasts::new(bootstrap.char_id, spell_metadata, event_tx.clone());

    let flood_zone_messages: Vec<(u16, Vec<u8>)> = Vec::new();
    // The character's config word, seeded by the login packet inside the flood and refreshed by
    // each s2c 0x0B4; a toggle command reads it (see `track_config_word`).
    let config_flags: u32 = 0;
    // The race byte of the character's own appearance, from s2c 0x051 (see `track_self_race`).
    let self_race: Option<u8> = None;
    let mut ctx = MapConnectionContext {
        event_tx: event_tx.clone(),
        self_char_id: bootstrap.char_id,
        character_name: bootstrap.char_name.to_string(),
        server_last_seq,
        total_subs,
        enterzone_seen,
        flood_zone_messages,
        config_flags,
        self_race,
        self_server_status: ffxi_proto::decode::animation::NONE,
        self_charmed: false,
        self_costume: false,
        pending_event_end,
        pending_linkshell_requests: Vec::new(),
        pending_actor_requests: Default::default(),
        actor_sync: Default::default(),
        unity_requests: Default::default(),
        cutscene,
        self_act_index,
        name_cache,
        target_cache: Default::default(),
        kind_cache: Default::default(),
        claim_cache: Default::default(),
        name_miss_dedup,
        current_zone_id,
        current_zone_sub_no: None,
        main_job,
        zone_songs: Default::default(),
        conquest_awaiting: false,
        deferred_zone_lines: None,
        self_pos,
        self_pos_seeded,
        npc_name_resolver,
        emote_text_resolver,
        sysmes_resolver,
        mes_basic_resolver,
        own_monster,
        treasure_pool,
        was_in_mog_house: flood_in_mog_house,
        mog,
        shop_session: flood_shop,
        spell_recasts,
        zoneline_spawn_fallback: spawn_fallback,
        blue_magic_receipts,
        vana_clock,
        casting_time: cfg.casting_time.clone(),
        music: cfg.music.clone(),
        event_ground: cfg.event_ground.clone(),
        style_lock: cfg.style_lock.clone(),
        job_mastery: cfg.job_mastery.clone(),
        background_aspect: cfg.background_aspect.clone(),
        event_work,
        emote_files,
        chocobo_race: context::ChocoboRaceScope(cfg.chocobo_race_data.clone()),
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
    };
    let self_login_received = drain_zone_flood(
        map,
        &mut ctx,
        FloodDrain {
            names: &autotranslate_names,
            deadline: flood_deadline,
            break_on_idle: false,
            ack_at_send: None,
        },
        chat_receipts,
    )
    .await;
    ctx.zoneline_spawn_fallback = None;
    log_flood_outcome(iteration, &ctx, self_login_received);

    let mut sub_seq: u16 = map_client::BOOTSTRAP_SUB_SYNC.wrapping_add(1);

    // The server ignores these requests until it has placed the character in
    // the zone, and its first zone-in datagram follows that step. A slow zone
    // load can outlast the drain; the keepalive loop then sends the requests
    // after its first fresh datagram.
    let zone_in_requests_deferred = ctx.total_subs == 0;
    let mut group_list_deferred = false;
    if zone_in_requests_deferred {
        tracing::info!(
            "no zone-in datagram before GAMEOK; the keepalive loop sends the zone-in requests"
        );
    } else {
        // The reference sends 0x00C GAMEOK and 0x061 CLISTATUS in one datagram at
        // zone-in; the server answers the pair with two status sets. Separate
        // datagrams yield one set and a wrong final Unity chat preference.
        let mut payload = build_subpacket_gameok(sub_seq);
        sub_seq = sub_seq.wrapping_add(1);
        // c2s 0x076 GROUP_LIST_REQ goes before 0x061 so the roster lands ahead of
        // self's GROUP_ATTR. The server drops it while the character is in an
        // event; the keepalive loop sends it once the event clears.
        // The reference sends no 0x076 on a zone hop, so only the first zone-in
        // asks for the roster. Unverified lead: which packet brings the roster
        // after a hop is not recorded.
        if iteration > 1 {
            tracing::info!("zone hop; no 0x076 GROUP_LIST_REQ");
        } else if ctx.pending_event_end.is_empty() && !ctx.mog.zone_in_event_queued() {
            payload.extend(build_subpacket_group_list_req(sub_seq));
            sub_seq = sub_seq.wrapping_add(1);
        } else {
            group_list_deferred = true;
            tracing::info!(
                pending_events = ctx.pending_event_end.len(),
                "in-event at zone-in; deferring 0x076 GROUP_LIST_REQ until the event clears"
            );
        }
        // c2s 0x061 requests the local player's status block, the only source of
        // group data on zone-in for a solo player.
        payload.extend(build_subpacket_clistatus(sub_seq));
        sub_seq = sub_seq.wrapping_add(1);
        push_zone_entry_settings(&mut payload, &ctx, &mut sub_seq);
        payload.extend(build_subpacket_battlefield_req(sub_seq));
        sub_seq = sub_seq.wrapping_add(1);
        // A shell reported equipped in the zone-in burst (s2c 0x0E0) is asked
        // for its message as the reference does.
        for (index, second) in std::mem::take(&mut ctx.pending_linkshell_requests) {
            payload.extend(build_subpacket_linkshell_slot_request(
                sub_seq, index, second,
            ));
            sub_seq = sub_seq.wrapping_add(1);
        }
        map.send_encrypted(&payload, datagram_header_id(sub_seq), ctx.server_last_seq)
            .await?;
        tracing::info!(
            sub_seq,
            ack = ctx.server_last_seq,
            "sent 0x00C GAMEOK, 0x076, 0x061 CLISTATUS, 0x118 and 0x112 in one datagram (zone-in)"
        );
    }
    let announcement = InZoneAnnouncement {
        area_names,
        welcome: (iteration == 1)
            .then(|| crate::server_message::welcome_line(world_name))
            .flatten(),
        cert_sha256,
    };
    // InZone needs the self position seed: without it the session cannot
    // spawn the player. A seed that lands later completes the same
    // announcement from the keepalive loop.
    let pending_in_zone = if ctx.self_pos_seeded {
        ctx.deferred_zone_lines = announcement.publish(
            event_tx,
            &ctx.mog,
            ctx.current_zone_id,
            accepted_link_diagnostics(map, ctx.server_last_seq, sub_seq, 0),
        );
        None
    } else {
        tracing::warn!("bootstrap completed without a self position seed; InZone waits for it");
        Some(announcement)
    };

    keepalive_loop(
        map,
        ctx,
        KeepaliveStart {
            sub_seq,
            group_list_deferred,
            zone_in_requests_deferred,
            zone_hop: iteration > 1,
            event_end: cfg.event_end,
            pending_in_zone,
            autotranslate_names,
            spell_table,
            search_endpoint: crate::search_client::SearchEndpoint {
                host: cfg.server.clone(),
                port: cfg.search_port,
            },
            request_server_message: iteration == 1,
            login,
        },
        cmd_rx,
        pending_key_items_seen,
        chat_receipts,
    )
    .await
}

/// Reports what the zone-in flood delivered and which seeds the keepalive loop still waits for.
fn log_flood_outcome(iteration: u32, ctx: &MapConnectionContext, self_login_received: bool) {
    tracing::info!(
        iteration,
        total_subs = ctx.total_subs,
        server_last_seq = ctx.server_last_seq,
        self_pos_seeded = ctx.self_pos_seeded,
        "zone-in flood drained"
    );
    // The self-position seed (CHAR_PC) is the only hard bootstrap requirement:
    // without it we cannot seed outbound POS. The s2c 0x00A LOGIN (vendor/server/
    // src/map/packets/c2s/0x00a_login.cpp GP_CLI_COMMAND_LOGIN::process) carries
    // the voyage timing but rides a second datagram behind the zone-in burst, so
    // it is not a hard gate — if it did not land in the pre-GAMEOK drain it is
    // still processed opportunistically by the keepalive loop (handle_sub_packet).
    if !ctx.self_pos_seeded {
        tracing::warn!(
            iteration,
            current_zone_id = ctx.current_zone_id,
            "zone-in flood ended without a self-position seed (no CHAR_PC for self \
             before deadline) — outbound POS suppressed until a CHAR_PC for self lands"
        );
    }
    if !self_login_received {
        tracing::info!(
            iteration,
            total_subs = ctx.total_subs,
            server_sync = ctx.server_last_seq,
            "self 0x00A LOGIN not in the pre-GAMEOK drain (voyage timing deferred \
             to the keepalive loop)"
        );
    }
}

/// Appends the settings the zone-in burst sends after 0x061.
///
/// The reference sends c2s 0x118 with Active at every zone-in, even when the
/// server holds Inactive; the server answers with a second status set that
/// carries the final Unity chat preference. It sends the recorded style lock
/// state as c2s 0x053 after that
/// (docs/slash-command-november-retrial-observations.json, `zone_in`). The job
/// master display flag, c2s 0x11B, goes between the two
/// (docs/observation-readings-reference-implement-084c-w468-20261225.json).
fn push_zone_entry_settings(payload: &mut Vec<u8>, ctx: &MapConnectionContext, sub_seq: &mut u16) {
    payload.extend(build_subpacket_unity_chat_setting(*sub_seq, true));
    *sub_seq = sub_seq.wrapping_add(1);
    payload.extend(build_subpacket_job_mastery_zone_entry(
        *sub_seq,
        ctx.job_mastery.shown(ctx.self_char_id),
    ));
    *sub_seq = sub_seq.wrapping_add(1);
    if let Some(mode) = ctx.style_lock.zone_entry_mode(ctx.self_char_id) {
        payload.extend(build_subpacket_style_lock(
            *sub_seq,
            mode.as_u8(),
            false,
            &[],
        ));
        *sub_seq = sub_seq.wrapping_add(1);
    }
}

/// What the session publishes when it claims InZone: the stage, the area
/// entry line, the welcome line after login, and the accepted key. The
/// bootstrap publishes it when the self position seed lands in its drain;
/// otherwise the keepalive loop publishes it when the seed lands later.
struct InZoneAnnouncement {
    area_names: crate::area_line::AreaNames,
    welcome: Option<crate::state::ChatLine>,
    cert_sha256: Option<String>,
}

impl InZoneAnnouncement {
    /// `link` comes from [`accepted_link_diagnostics`]; this adds the
    /// certificate digest. Returns the entry lines when the zone id is not
    /// known yet: the 0x00A LOGIN can land after GAMEOK (see the zone-in
    /// drain note above), and its handler emits them through
    /// [`DeferredZoneLines::publish`].
    fn publish(
        self,
        event_tx: &EventSender,
        mog: &SelfMogState,
        zone: u16,
        link: Diagnostics,
    ) -> Option<DeferredZoneLines> {
        emit_stage(event_tx, Stage::InZone);
        let lines = DeferredZoneLines {
            area_names: self.area_names,
            welcome: self.welcome,
        };
        let deferred = if zone == 0 {
            Some(lines)
        } else {
            lines.publish(event_tx, mog, zone);
            None
        };
        let _ = event_tx.send(AgentEvent::Diagnostics {
            diagnostics: Diagnostics {
                cert_sha256: self.cert_sha256,
                ..link
            },
        });
        deferred
    }
}

/// The zone-entry chat lines that wait for the 0x00A LOGIN zone id.
struct DeferredZoneLines {
    area_names: crate::area_line::AreaNames,
    welcome: Option<crate::state::ChatLine>,
}

/// Emits the entry lines held when InZone was claimed before the 0x00A LOGIN
/// zone id arrived; a zero zone keeps them waiting.
fn publish_deferred(
    pending: &mut Option<DeferredZoneLines>,
    event_tx: &EventSender,
    mog: &SelfMogState,
    zone: u16,
) {
    if zone != 0 {
        if let Some(lines) = pending.take() {
            lines.publish(event_tx, mog, zone);
        }
    }
}

impl DeferredZoneLines {
    fn publish(self, event_tx: &EventSender, mog: &SelfMogState, zone: u16) {
        // `myroom` is the decoded MH interior model, so it is `None` for a
        // MYROOM login that is not a Mog House (the Feretory alias and the
        // MYROOM_NONE sentinel); those entries name their zone instead.
        let mog_entry = mog.myroom.as_ref().map(|room| {
            if room.sub_map == decode::ServerLoginMyroom::SUB_MAP_2F {
                crate::area_line::MogHouseFloor::Second
            } else {
                crate::area_line::MogHouseFloor::First
            }
        });
        if let Some(line) = self.area_names.entry_line(zone, mog_entry) {
            let _ = event_tx.send(AgentEvent::ChatLine { line });
        }
        if let Some(line) = self.welcome {
            let _ = event_tx.send(AgentEvent::ChatLine { line });
        }
    }
}

/// The link state reported with an accepted, in-zone session.
fn accepted_link_diagnostics(
    map: &MapClient,
    server_last_seq: u16,
    sub_seq: u16,
    last_server_packet_age_ms: u64,
) -> Diagnostics {
    Diagnostics {
        stage: Some(Stage::InZone),
        blowfish_status: Some(BlowfishStatus::Accepted),
        sync_in: Some(server_last_seq),
        sync_out: Some(datagram_header_id(sub_seq)),
        last_server_packet_age_ms: Some(last_server_packet_age_ms),
        cert_sha256: None,
        map_server_addr: Some(map.server_addr().to_string()),
    }
}

/// The TALKNUM family resolves against the zone dialog DAT owned by the
/// keepalive loop's DialogSession, so bodies arriving during the flood are
/// buffered and replayed once it exists — never dropped silently. This cap
/// bounds memory against a misbehaving server; zone onZoneIn lua emits only
/// a handful of messageSpecial lines (e.g.
/// vendor/server/scripts/zones/Attohwa_Chasm/Zone.lua).
const FLOOD_ZONE_MESSAGE_MAX: usize = 32;

fn should_break_flood(break_on_idle: bool, self_pos_seeded: bool) -> bool {
    break_on_idle || self_pos_seeded
}

/// Reports the items whose names the last packets looked up, in chat tokens or
/// in a message's item macro.
fn report_item_lookups<const N: usize>(
    event_tx: &EventSender,
    lookups: [Option<&ffxi_dat::autotranslate_names::ItemLookups>; N],
) {
    let ids: Vec<u16> = lookups
        .into_iter()
        .flatten()
        .flat_map(|source| source.take())
        .collect();
    if !ids.is_empty() {
        let _ = event_tx.send(AgentEvent::ItemNamesLookedUp { ids });
    }
}

/// When a zone-in drain stops.
struct FloodDrain<'a> {
    names: &'a ffxi_dat::autotranslate_names::InstalledNames,
    deadline: std::time::Instant,
    break_on_idle: bool,
    /// The ack the last c2s carried; a datagram stamped differently proves the server took it.
    ack_at_send: Option<u16>,
}

/// Drains and processes zone-in traffic until `deadline`, or earlier once the
/// socket has been idle for one recv window: unconditionally when
/// `break_on_idle`, otherwise only after the self position seed (CHAR_PC) has
/// landed. The s2c 0x00A LOGIN is tracked (returned) for voyage timing but is
/// not a break condition — it rides a second datagram behind the zone-in burst,
/// so gating the break on it stalls the whole bootstrap when that datagram is
/// late or lost.
/// vendor/server/src/map/packets/s2c/0x00a_login.cpp
/// When `ack_at_send` is Some (post-send quiescence), also breaks as soon as a
/// datagram stamped differently from that ack arrives — the server's id only
/// advances when it accepts one of our c2s, so any post-acceptance stamp is
/// exactly the next fresh ack and there is no reason to keep waiting for idle.
/// Every received datagram refreshes `*server_last_seq` so the next c2s can
/// carry a fresh ack (see parse()'s retransmit guard).
async fn drain_zone_flood(
    map: &MapClient,
    ctx: &mut MapConnectionContext,
    drain: FloodDrain<'_>,
    chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let mut self_login_received = false;
    while std::time::Instant::now() < drain.deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(500), map.recv_decrypted())
            .await
        {
            Ok(Ok(buf)) => {
                let header = framing::Header::read(&buf[..framing::FFXI_HEADER_SIZE]);
                ctx.server_last_seq = header.id_and_size;
                for sub in framing::walk_sub_packets(&buf[framing::FFXI_HEADER_SIZE..]).flatten() {
                    ctx.total_subs += 1;
                    if ZONE_MESSAGE_OPCODES.contains(&sub.opcode) {
                        ctx.hold_zone_line(sub.opcode, sub.data);
                        continue;
                    }
                    if sub.opcode == ffxi_proto::map::s2c::LOGIN {
                        self_login_received |= decode::ServerLogin::decode(sub.data)
                            .is_ok_and(|login| login.unique_no == ctx.self_char_id);
                    }
                    track_config_word(sub.opcode, sub.data, &mut ctx.config_flags);
                    track_self_race(sub.opcode, sub.data, &mut ctx.self_race);
                    // GP_CLI_COMMAND_GAMEOK::process answers c2s 0x00C with ENTERZONE
                    // first (vendor/server/src/map/packets/c2s/0x00c_gameok.cpp), so on a
                    // fast link it lands inside this post-GAMEOK drain instead of the
                    // keepalive loop. Record it here; the in-loop check still covers slow links.
                    if sub.opcode == ffxi_proto::map::s2c::ENTERZONE {
                        ctx.enterzone_seen = true;
                    }
                    handle_sub_packet(&sub, ctx, drain.names, chat_receipts);
                }
                ctx.sysmes_resolver.release_held(&ctx.event_tx);
                report_item_lookups(
                    &ctx.event_tx,
                    [
                        Some(&drain.names.item_lookups),
                        Some(&ctx.sysmes_resolver.item_lookups),
                        ctx.mes_basic_resolver.item_lookups(),
                    ],
                );
                // Post-send quiesce: the server's id only advances when it accepts one of our c2s
                // (vendor/server/src/map/map_networking.cpp MapNetworking::parse), so any datagram stamped differently
                // from the ack we just sent proves acceptance — break instead of waiting for idle.
                // Waiting for idle in a busy zone runs the full FLOOD_DRAIN_CAP with zero c2s sent,
                // and LSB flips isLinkDead at 5 s of c2s silence (vendor/server/src/map/
                // map_session_container.cpp MapSessionContainer::cleanupSessions) — marking us disconnecting mid-zone-in.
                if drain
                    .ack_at_send
                    .is_some_and(|ack| ctx.server_last_seq != ack)
                {
                    break;
                }
            }

            // After a zone change the socket keeps its port under the new key,
            // so a late datagram from the previous zone fails to decode here.
            // Drop it and keep waiting; the deadline still bounds the drain.
            // A socket error still ends the drain.
            Ok(Err(e)) if e.downcast_ref::<std::io::Error>().is_some() => break,
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "discarding undecodable datagram during zone-in drain");
            }

            Err(_) => {
                if should_break_flood(drain.break_on_idle, ctx.self_pos_seeded) {
                    break;
                }
            }
        }
    }
    self_login_received
}

/// Keeps the session's config word current. The login packet's `ConfData` seeds it and each
/// s2c 0x0B4 replaces it; both carry the same `playerConfig` words. Both can land inside the
/// zone-in flood, before the keepalive loop runs, so both receive loops call this. Without the
/// seed, a bare toggle such as `/displayhead` would read a zero word and raise a flag that is
/// already raised.
/// Record the race byte of the character's own appearance (s2c 0x051), which
/// selects the gender branch of event text. The zone-in flood carries the first
/// one, so both receive loops call this, like [`track_config_word`].
fn track_self_race(opcode: u16, body: &[u8], self_race: &mut Option<u8>) {
    if opcode != ffxi_proto::map::s2c::GRAP_LIST {
        return;
    }
    if let Some(decode::LookData::Equipped { race, .. }) = decode::LookData::decode_grap_list(body)
    {
        *self_race = Some(race);
    }
}

/// Follows the character's own animation byte, which s2c 0x00A and 0x037 carry.
fn track_self_server_status(opcode: u16, body: &[u8], self_char_id: u32, status: &mut u8) {
    use ffxi_proto::map::s2c;
    let own = match opcode {
        s2c::LOGIN => decode::PosHead::decode(body)
            .ok()
            .map(|head| (head.unique_no, head.server_status)),
        s2c::CHAR_STATUS => decode::CharStatus::decode(body)
            .ok()
            .map(|own| (own.unique_no, own.server_status)),
        _ => None,
    };
    if let Some((unique_no, server_status)) = own {
        if unique_no == self_char_id {
            *status = server_status;
        }
    }
}

fn track_self_jump_flags(
    opcode: u16,
    body: &[u8],
    self_char_id: u32,
    charmed: &mut bool,
    costume: &mut bool,
) {
    if opcode != ffxi_proto::map::s2c::CHAR_STATUS {
        return;
    }
    if let Ok(own) = decode::CharStatus::decode(body) {
        if own.unique_no == self_char_id {
            *charmed = own.charmed;
            *costume = own.costume_id != 0;
        }
    }
}

fn config_word_of(opcode: u16, body: &[u8]) -> Option<u32> {
    match opcode {
        ffxi_proto::map::s2c::LOGIN => decode::ServerLogin::config_word(body),
        ffxi_proto::map::s2c::CONFIG_FLAGS => body
            .get(0..4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap())),
        _ => None,
    }
}

fn track_config_word(opcode: u16, body: &[u8], config_flags: &mut u32) {
    if let Some(word) = config_word_of(opcode, body) {
        *config_flags = word;
    }
}

fn classify_char_npc(look_size: Option<u16>, owned_by_pc: bool, monster_flag: bool) -> EntityKind {
    match look_size {
        // The reference takes its monster bit from Flags1.MonsterFlag alone, not from the
        // targid: a spawned dynamic NPC draws as an NPC
        // (docs/nameplate-rules-paired-implement-084c-w700-20261226.json). LSB writes the
        // STATUS_TYPE enum into that byte, so the bit reads set for mobs (allegiance MOB spawns
        // as STATUS_TYPE::UPDATE) and clear for NPCs (status NORMAL).
        Some(0) | Some(5) | Some(6) => {
            if owned_by_pc {
                EntityKind::Pet
            } else if monster_flag {
                EntityKind::Mob
            } else {
                EntityKind::Npc
            }
        }
        // An equipped (player-race) look with the flag set draws as a monster
        // in the reference (Renfred 17645810, kuluu-next-w7r7.122). Pets
        // owned by a player and the chocobo look (7) were not observed.
        Some(1) if monster_flag && !owned_by_pc => EntityKind::Mob,
        Some(1) | Some(7) => EntityKind::Npc,
        Some(2) | Some(3) | Some(4) => EntityKind::Other,

        _ => EntityKind::Other,
    }
}

/// Dedup'd warning for sub-packet payloads that fail to decode in
/// [`handle_sub_packet`]: WARN on the first failure per opcode (per process),
/// DEBUG thereafter, so a malformed stream cannot spam the log (kuluu-zkuf).
/// The semantic log of one s2c 0x111, in slot order.
fn roe_active_log(log: &decode::RoeActiveLog) -> kuluu_snapshot::RoeActiveLog {
    kuluu_snapshot::RoeActiveLog {
        slots: log
            .words
            .iter()
            .map(|&word| kuluu_snapshot::RoeLogSlot {
                id: decode::RoeActiveLog::record_id(word),
                count: decode::RoeActiveLog::count(word),
            })
            .collect(),
    }
}

fn warn_decode_err(opcode: u16, err: impl std::fmt::Display) {
    if first_decode_err(opcode) {
        tracing::warn!(
            opcode = format_args!("{opcode:#06x}"),
            error = %err,
            "sub-packet decode failed; packet dropped \
             (further failures for this opcode logged at DEBUG)"
        );
    } else {
        tracing::debug!(
            opcode = format_args!("{opcode:#06x}"),
            error = %err,
            "sub-packet decode failed; packet dropped"
        );
    }
}

/// True the first time `opcode` is seen (per process) — the dedup gate for
/// [`warn_decode_err`].
fn first_decode_err(opcode: u16) -> bool {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static SEEN: OnceLock<Mutex<HashSet<u16>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|mut seen| seen.insert(opcode))
        .unwrap_or(true)
}

// Read-once env switch for the gated diagnostics in this module (same pattern as
// kuluu-render's env_flags::env_flag): any value enables, unset disables.
fn env_flag(cell: &'static std::sync::OnceLock<bool>, name: &str) -> bool {
    *cell.get_or_init(|| std::env::var_os(name).is_some())
}

/// Special-pose wire diagnostics on target "special" (RUST_LOG=special=debug): raw
/// status/sub observations for every CHAR_NPC update that could drive a special-pose
/// transition.
fn special_wire_log_enabled() -> bool {
    tracing::enabled!(target: "special", tracing::Level::DEBUG)
}

/// Whether an inventory packet's lock byte means the slot is committed to something in flight —
/// an item use, a synth, a trade offer — and so cannot be picked. Not the same question as
/// `lock_flg != 0`: an equipped or bazaar-priced slot is permanently locked and still selectable
/// (vendor/server/src/map/packets/s2c/0x020_item_attr.cpp lockFlagFor).
fn slot_unselectable(lock_flg: u8) -> bool {
    lock_flg == decode::lock_flg::NO_SELECT
}

/// Whether a sub-packet is the server's refusal of a zone-line request. The
/// map server answers a denied 0x05E with system message 2 ("You could not
/// enter the next area.", one of the five identical ROM entries 0-4) and a
/// 0x065 position reset. Message 138 ("You cannot enter the next area while
/// mounted.") refuses a mounted crossing the same way. Either answers the
/// request, so the MAPRECT watchdog must not later report it as dropped.
fn is_zone_change_denial(sub: &framing::SubPacket<'_>) -> bool {
    sub.opcode == ffxi_proto::map::s2c::SYSTEMMES
        && decode::SystemMessage::decode(sub.data)
            .is_ok_and(|m| m.message_id <= 4 || m.message_id == 138)
}

fn handle_sub_packet(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    chat_receipts: &mut ChatReceiptScope,
) {
    let MapConnectionContext {
        event_tx,
        self_char_id,
        blue_magic_receipts,
        pending_linkshell_requests,
        self_server_status,
        self_charmed,
        self_costume,
        pending_actor_requests,
        conquest_awaiting,
        ..
    } = &mut *ctx;
    let self_char_id = *self_char_id;
    use ffxi_proto::map::s2c;
    if sub.opcode == s2c::LOGIN {
        pending_actor_requests.clear();
        *conquest_awaiting = false;
    }
    track_self_server_status(sub.opcode, sub.data, self_char_id, self_server_status);
    track_self_jump_flags(
        sub.opcode,
        sub.data,
        self_char_id,
        self_charmed,
        self_costume,
    );
    chat_receipts.observe(self_char_id, sub.opcode, sub.data, event_tx);
    blue_magic_receipts.observe(sub.opcode, sub.data, event_tx);
    if sub.opcode == ffxi_proto::self_chat::LINKSHELL_SLOT_OPCODE {
        if let Ok(slot) = ffxi_proto::self_chat::LinkshellSlot::decode(sub.data) {
            if chat_receipts.shell_message_due(&slot) {
                pending_linkshell_requests.push((slot.index, slot.slot == 2));
            }
        }
    }
    if sub.opcode == ffxi_proto::automaton::OPCODE {
        // Only the main-job record is an own automaton set; a sub-job PUP record is not.
        if let Ok(Some(record)) = ffxi_proto::automaton::AutomatonRecord::decode(sub.data) {
            if !record.sub {
                let _ = event_tx.send(AgentEvent::SelfAutomatonUpdated {
                    automaton: Box::new(automaton_snapshot(record)),
                });
            }
        }
    }
    if sub.opcode == ffxi_proto::monstrosity::RECORD_OPCODE {
        if let Ok(Some(record)) = ffxi_proto::monstrosity::MonstrosityRecord::decode(sub.data) {
            let _ = event_tx.send(AgentEvent::MonstrosityRecordReceived { record });
        }
    }
    let config = match sub.opcode {
        s2c::LOGIN => sub.data.get(decode::ServerLogin::CONF_DATA_OFFSET..),
        s2c::CONFIG_FLAGS => Some(sub.data),
        _ => None,
    };
    if sub.opcode == s2c::CONFIG_FLAGS {
        if let Some(mask) = sub.data.get(decode::PARTY_LANGUAGES_OFFSET) {
            let _ = event_tx.send(AgentEvent::PartyLanguagesReceived { mask: *mask });
        }
    }
    if let Some(words) = config.and_then(decode::player_chat_filter_words) {
        let _ = event_tx.send(AgentEvent::ChatFilterWordsReceived { words });
    }
    if let Some(word) = config_word_of(sub.opcode, sub.data) {
        let _ = event_tx.send(AgentEvent::ConfigWordReceived { word });
    }
    if !handlers::dispatch(sub, ctx, autotranslate_names, chat_receipts) {
        tracing::trace!(
            opcode = format!("0x{:03x}", sub.opcode),
            len = sub.data.len(),
            "unhandled sub-packet"
        );
    }
}

const NAME_MISS_DEDUP_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);

// vendor/server/src/map/entities/base_entity.h UPDATETYPE
const UPDATE_HP: u8 = 0x04;
const UPDATE_NAME: u8 = 0x08;

// vendor/server/src/map/packets/entity_update.cpp flags1_t MonsterFlag
const MONSTER_FLAG: u8 = 0x01;

// vendor/server/src/map/packets/entity_update.cpp CEntityUpdatePacket::updateWith
// (UPDATE_HP block, PMaster of TYPE_PC); packet offsets include the sub-header.
const PET_OWNER_FLAGS_OFFSET: usize = 0x27 - framing::SUBPACKET_HEADER_SIZE;
const PET_OWNED_BY_PC: u8 = 0x08;

const IPV4_OCTET_MASK: u32 = 0xFF;

const KEY3_SEED_MULTIPLIER: u8 = 0x37;
const KEY3_SEED_XOR: u8 = 0x5a;

const PENDING_EVENT_END_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

// Retail locks movement during events, so there is no upstream value: player
// drift past this (above rubber-band jitter, ~one deliberate step at 5 yalm/s)
// releases a pinned message-dialog as walked-away rather than waiting out the grace.
// That retail locks movement this way is unverified.
const EVENT_WALKAWAY_YALMS: f32 = 2.0;

const NAME_MISS_BODY_HEX_CAP: usize = 96;

/// Marker the auto-release diagnostic line carries. The live event tests assert its
/// absence to prove the event played rather than being skipped, so a silent
/// reword here would turn every one of them permanently green.
pub const EVENT_AUTO_SKIPPED_MARKER: &str = "auto-skipped";

fn record_name_miss(
    opcode: u16,
    unique_no: u32,
    act_index: u16,
    body: &[u8],
    name_miss_dedup: &mut std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    >,
    event_tx: &EventSender,
) {
    use crate::state::NameMissKind;
    let send_flag = body.get(6).copied().unwrap_or(0);
    let miss_kind = if send_flag & UPDATE_NAME == 0 {
        NameMissKind::NameBitClear
    } else {
        NameMissKind::NameBitSetExtractionFailed
    };
    let now = std::time::Instant::now();
    if let Some(prev) = name_miss_dedup.get(&(unique_no, miss_kind)) {
        if now.duration_since(*prev) < NAME_MISS_DEDUP_WINDOW {
            return;
        }
    }
    name_miss_dedup.insert((unique_no, miss_kind), now);

    let n = body.len().min(NAME_MISS_BODY_HEX_CAP);
    let mut body_hex = String::with_capacity(n * 2);
    for b in &body[..n] {
        use std::fmt::Write;
        let _ = write!(body_hex, "{:02x}", b);
    }
    let at_unix_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let miss = crate::state::NameExtractionMiss {
        opcode,
        unique_no,
        act_index,
        send_flag,
        body_len: body.len(),
        body_hex,
        miss_kind,
        at_unix_ms,
    };

    if miss_kind == NameMissKind::NameBitSetExtractionFailed {
        tracing::debug!(
            opcode = format!("0x{:03x}", opcode),
            unique_no = format!("0x{:08x}", unique_no),
            act_index = format!("0x{:04x}", act_index),
            send_flag = format!("0x{:02x}", send_flag),
            body_len = body.len(),
            "name extraction failed with Name bit SET — investigate offset/validation",
        );
    }
    let _ = event_tx.send(AgentEvent::NameExtractionMiss { miss });
}

/// The one local warning the client publishes for each event trigger rejected
/// because another event is active. Live-observed baseline text (chat mode
/// 191, empty sender) in docs/event-overlap-live-observations.json.
const EVENT_OVERLAP_WARNING: &str = "Another event was called while current event was running.";

/// Chat mode of the overlap warning; it draws white like event dialogue.
/// Unverified lead: does the reference use this mode?
const EVENT_OVERLAP_LOG_MODE: u8 = 191;

fn is_participant_cue(cue: &crate::event_dialog::ResolvedCue) -> bool {
    matches!(
        cue,
        crate::event_dialog::ResolvedCue::Scene(crate::state::CutsceneCue::EventParticipant { .. })
    )
}

/// Pushes a begin's participant cues once a cutscene session is open. Every
/// begin carries them, so they open no session; a begin that ends without
/// one drops them.
fn push_participant_cues(
    cutscene: &mut crate::event_dialog::CutsceneScope,
    participants: &mut Vec<crate::event_dialog::ResolvedCue>,
    event_tx: &EventSender,
) {
    if !cutscene.is_open() {
        return;
    }
    for cue in participants.drain(..) {
        cutscene.push(cue, event_tx);
    }
}

/// Route a server-initiated event into the event VM: display it when the VM
/// can drive it (EVENT_END goes out when the script ends), auto-release it
/// otherwise so the char never sticks server-side InEvent (which rejects
/// zonelines, logout, and ~100 other c2s until 0x05B lands).
fn begin_server_event(
    dialog_session: &mut crate::event_dialog::DialogSession,
    trigger: EventTrigger,
    ctx: &mut MapConnectionContext,
    auto_event_end: &mut Vec<(u32, u16, u16, u32)>,
) {
    let MapConnectionContext {
        event_tx,
        current_zone_id,
        self_pos: position,
        cutscene,
        pending_event_end,
        name_cache,
        target_cache,
        ..
    } = ctx;
    let current_zone_id = *current_zone_id;
    let event_tx = &*event_tx;
    let name_cache = &*name_cache;
    let target_cache = &*target_cache;
    let (zone_id, unique_no, act_index, event_id) = (
        trigger.event_zone,
        trigger.unique_no,
        trigger.act_index,
        trigger.event_id,
    );
    if dialog_session.active_end().is_none() {
        cutscene.prepare_actors(trigger.mode, dialog_session);
        dialog_session.set_actor_names(target_cache, name_cache);
    }
    let server_mode = trigger.mode;
    let Ok(outcome) = dialog_session.begin(trigger) else {
        tracing::debug!(
            unique_no,
            act_index,
            event_id,
            "ignored overlapping event trigger"
        );
        // A rejected overlap leaves the active event, its cues, and its
        // pending completion untouched; the only output is this one local
        // chat line, matching the observed baseline warning.
        let _ = event_tx.send(AgentEvent::ChatLine {
            line: ChatLine {
                spans: Vec::new(),
                channel: ChatChannel::GameMessage {
                    log_mode: Some(EVENT_OVERLAP_LOG_MODE),
                },
                sender: String::new(),
                text: EVENT_OVERLAP_WARNING.into(),
                server_ts: 0,
                relation: None,
                result: None,
                battle: None,
            },
        });
        return;
    };
    cutscene.set_server_mode(server_mode, event_tx);
    event_transport::queue_initial(
        dialog_session,
        (unique_no, act_index, event_id),
        current_zone_id,
        position,
        event_tx,
    );
    let (mut participants, cues): (Vec<_>, Vec<_>) = dialog_session
        .take_cues()
        .into_iter()
        .partition(is_participant_cue);
    let dialogs = dialog_session.take_published_dialogs();
    let published_start = !dialogs.is_empty();
    if published_start {
        let id = crate::event_dialog::agent_event_id(unique_no, event_id);
        cutscene.start(id, event_tx);
        let _ = event_tx.send(AgentEvent::EventStart { event_id: id });
    }
    if dialog_session.take_frame_closed() {
        let _ = event_tx.send(AgentEvent::DialogDismissed);
    }
    // A choreography-only script runs to completion inside `begin`, so its
    // cues have to open and close a session of their own or nothing downstream
    // would ever see them.
    if !cues.is_empty() {
        cutscene.start(
            crate::event_dialog::agent_event_id(unique_no, event_id),
            event_tx,
        );
    }
    push_participant_cues(cutscene, &mut participants, event_tx);
    for cue in cues {
        cutscene.push(cue, event_tx);
    }
    publish_event_dialogs(
        dialogs,
        event_tx,
        cutscene,
        target_cache,
        name_cache,
        dialog_session.item_wording(),
    );
    match outcome {
        crate::event_dialog::Begin::Frame(mut dialog) => {
            cutscene.start(dialog.event_id, event_tx);
            push_participant_cues(cutscene, &mut participants, event_tx);
            if !published_start {
                let _ = event_tx.send(AgentEvent::EventStart {
                    event_id: dialog.event_id,
                });
            }
            attribute_event_speaker(&mut dialog, cutscene, target_cache, name_cache);
            emit_event_speech_to_chat(event_tx, &dialog, dialog_session.item_wording());
            let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
            pending_event_end.push((unique_no, act_index, event_id));
        }
        crate::event_dialog::Begin::Ended { end_para } => {
            cutscene.end(crate::event_dialog::EventSessionExit::ScriptEnded, event_tx);
            auto_event_end.push((unique_no, act_index, event_id, end_para));
        }
        crate::event_dialog::Begin::Waiting => {
            let id = crate::event_dialog::agent_event_id(unique_no, event_id);
            cutscene.start(id, event_tx);
            push_participant_cues(cutscene, &mut participants, event_tx);
            if !published_start {
                let _ = event_tx.send(AgentEvent::EventStart { event_id: id });
            }
            pending_event_end.push((unique_no, act_index, event_id));
        }
        crate::event_dialog::Begin::Undriveable { stopped_op, reason } => {
            tracing::warn!(
                zone = zone_id,
                unique_no = format!("0x{unique_no:08X}"),
                act_index,
                event_id,
                reason = reason.as_str(),
                stopped_op = ?stopped_op.map(|op| format!("0x{op:02X}")),
                "auto-releasing VM-undriveable event"
            );
            cutscene.end(crate::event_dialog::EventSessionExit::Cancelled, event_tx);
            auto_event_end.push((unique_no, act_index, event_id, 0));
            report_undriveable_event(event_tx, zone_id, event_id, stopped_op, reason);
        }
    }
}

/// Zone 0 with event 0 and no program is a placeholder start (instance entry
/// sends one), so it closes silently: the reference prints nothing there.
fn report_undriveable_event(
    event_tx: &EventSender,
    zone_id: u16,
    event_id: u16,
    stopped_op: Option<u8>,
    reason: crate::event_dialog::UndriveableReason,
) {
    if zone_id == 0 && event_id == 0 && stopped_op.is_none() {
        return;
    }
    let detail = match stopped_op {
        Some(op) => format!("unimplemented opcode 0x{op:02X}"),
        None => reason.as_str().to_owned(),
    };
    let _ = event_tx.send(AgentEvent::ChatLine {
        line: ChatLine::client_diagnostic(format!(
            "[event] cutscene {event_id} {EVENT_AUTO_SKIPPED_MARKER} ({detail})"
        )),
    });
    // The skip line above is the operator's marker, this is the cancel reason.
    let _ = event_tx.send(AgentEvent::Error {
        message: crate::event_dialog::cutscene_error_line(
            event_id,
            zone_id,
            stopped_op.unwrap_or(0),
            0,
            match reason {
                crate::event_dialog::UndriveableReason::StoppedOnOpcode => {
                    crate::event_dialog::StallReason::UnsupportedOpcode
                }
                _ => crate::event_dialog::StallReason::NoScriptForEvent,
            },
        ),
    });
}

/// Header id (u16 at datagram offset 0) for an outbound bundle, given the
/// next-unused subpacket sync: the sync of the last subpacket placed in the
/// bundle. LSB dispatches a subpacket only when its sync falls in
/// `(client_packet_id, header_id]`, then advances `client_packet_id` to the
/// header (vendor/server/src/map/map_networking.cpp MapNetworking::parse) — a header
/// counter that drifts from the subpacket syncs silently kills the session
/// (subpackets skipped, keepalive/entity flow still healthy). The server's
/// compares are not wrap-aware, so the one datagram straddling u16 wrap
/// (~every 65k sends) is dropped and flow resumes — same loss retail covers
/// by retransmitting unacked subpackets, which we don't implement.
/// That retail covers this loss by retransmit is unverified.
fn datagram_header_id(next_sub_sync: u16) -> u16 {
    next_sub_sync.wrapping_sub(1)
}

/// Reactor-local model of the self player's in-flight action (see
/// `keepalive_loop`). `bar` is Some only for spells; instant JA/WS/ranged set
/// only the `lock_until` re-issue gate.
struct CastInFlight {
    lock_until: std::time::Instant,
    bar: Option<CastBar>,
    /// The server sent MagicFinish while the gauge still ran. A move after
    /// it ends the bar as complete, not as an interruption.
    server_finished: bool,
}

/// Armed at send but not started: the bar waits for the server's own
/// BATTLE2 MagicStart so it cannot lead the cast pose and the "starts casting"
/// line by a round trip.
struct CastBar {
    name: String,
    total_ms: u32,
    /// The spell record's own cast time; the reference refuses a second spell once it has passed.
    record_ms: u32,
    started_at: Option<std::time::Instant>,
}

/// Drives the self cast bar from the server's own BATTLE2 action packets.
///
/// vendor/server/src/map/ai/states/magic_state.cpp CMagicState::init pushes the MagicStart
/// action_t as CAIContainer::enterState admits the state, i.e. synchronously inside the
/// 0x1A action handler (player_controller.cpp CPlayerController::Cast → ai_container.cpp CAIContainer::Internal_Cast),
/// so this packet is the server's cast-start instant and carries the same cast
/// pose and "starts casting" line. An interrupt reuses the MagicStart category
/// with an "sp*" FourCC (vendor/server/src/map/action/interrupts.cpp MagicInterrupt).
///
/// Only self-owned receipts update this optimistic projection.
/// Unknown start routines preserve the armed request and re-issue gate.
/// This projection is separate from baseline preparation lifecycle and timing.
fn apply_self_battle2_to_cast(
    self_char_id: u32,
    header: &Battle2Header,
    cast_in_flight: &mut Option<CastInFlight>,
    event_tx: &EventSender,
) {
    if header.actor_id != self_char_id {
        return;
    }
    let now = std::time::Instant::now();
    let mut clear = false;
    if let Some(c) = cast_in_flight.as_mut() {
        if let Some(bar) = c.bar.as_mut() {
            let started = bar.started_at.is_some();
            let end = |interrupted: bool| {
                if started {
                    let _ = event_tx.send(AgentEvent::SelfCastEnded { interrupted });
                }
            };
            match header.action_kind {
                ffxi_vocab::magic::CATEGORY_MAGIC_START => {
                    let routine = ffxi_vocab::magic::magic_start_routine(header.action_id);
                    if routine.is_some_and(|r| r.interrupt) {
                        end(true);
                        clear = true;
                    } else if routine.is_some() && !started {
                        bar.started_at = Some(now);
                        let _ = event_tx.send(AgentEvent::SelfCastStarted {
                            name: bar.name.clone(),
                            total_ms: bar.total_ms,
                        });
                        // The gate was armed a round trip ago; without this the bar
                        // would be cut short by exactly that round trip.
                        c.lock_until = c
                            .lock_until
                            .max(now + std::time::Duration::from_millis(u64::from(bar.total_ms)));
                    }
                }
                ffxi_vocab::magic::CATEGORY_MAGIC_FINISH => {
                    // The reference gauge outlasts the server's cast: keep the
                    // gate and bar until the keepalive tick ends them.
                    if started && now < c.lock_until {
                        c.server_finished = true;
                    } else {
                        end(false);
                        clear = true;
                    }
                }
                _ => {}
            }
        }
    }
    if clear {
        *cast_in_flight = None;
    }
}

/// Ends a spell's bar when the player moves. A cast the server already
/// finished ends as complete; any other started cast ends as interrupted.
fn end_cast_on_move(cast_in_flight: &mut Option<CastInFlight>, event_tx: &EventSender) {
    let Some(c) = cast_in_flight.as_ref() else {
        return;
    };
    let Some(bar) = &c.bar else {
        return;
    };
    if bar.started_at.is_some() {
        let _ = event_tx.send(AgentEvent::SelfCastEnded {
            interrupted: !c.server_finished,
        });
    }
    *cast_in_flight = None;
}

/// Releases an armed, not yet started cast when the server refuses it.
///
/// The re-issue gate is armed at send, before the server has accepted the cast.
/// A refusal addressed to the caster arrives as a 0x029 message and no
/// MagicStart follows, so without this the gate would block the next spell for
/// the whole cast time. A started cast keeps its gate; "wait longer" answers a
/// second request and says nothing about the one in flight.
fn release_refused_cast(self_char_id: u32, data: &[u8], cast_in_flight: &mut Option<CastInFlight>) {
    if data.len() < 24 || u32::from_le_bytes(data[0..4].try_into().unwrap()) != self_char_id {
        return;
    }
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
    if message_num == MSG_BASIC_WAIT_LONGER || !BATTLE_REJECTION_IDS.contains(&message_num) {
        return;
    }
    let started = cast_in_flight
        .as_ref()
        .and_then(|c| c.bar.as_ref())
        .is_some_and(|bar| bar.started_at.is_some());
    if !started {
        *cast_in_flight = None;
    }
}

/// How the keepalive loop starts, once the zone-in drain has ended.
struct KeepaliveStart {
    sub_seq: u16,
    /// 0x076 GROUP_LIST_REQ was skipped at zone-in because we were InEvent;
    /// fire it on the first tick after the event clears.
    group_list_deferred: bool,
    /// No zone-in datagram arrived before the bootstrap would have sent GAMEOK,
    /// 0x076 and 0x061; send them after the first fresh datagram.
    zone_in_requests_deferred: bool,
    /// A zone hop: the reference sends no 0x076 GROUP_LIST_REQ.
    zone_hop: bool,
    event_end: EventEndPolicy,
    /// Published once the self position seed lands, when the bootstrap ended
    /// without it.
    pending_in_zone: Option<InZoneAnnouncement>,
    autotranslate_names: ffxi_dat::autotranslate_names::InstalledNames,
    spell_table: Option<std::sync::Arc<ffxi_dat::spell_info::SpellTable>>,
    /// The search server listens beside the auth/lobby ports on
    /// session::Config::server, not on the per-zone map address.
    search_endpoint: crate::search_client::SearchEndpoint,
    /// The reference shows the server message in the chat log after login. Its behaviour after a
    /// zone change is not observed, so only the login zone asks.
    request_server_message: bool,
    /// The lobby login's masks, for c2s 0x0E0.
    login: crate::lobby_client::LoginMasks,
}

fn parse_logout_addr(
    logout: &decode::ServerLogout,
    current: std::net::SocketAddr,
) -> std::net::SocketAddr {
    let new_ip = logout.new_server_ip;
    let new_port = logout.new_server_port;
    if new_ip == 0 || new_port == 0 {
        return current;
    }
    let candidate: std::net::SocketAddr = format!(
        "{}.{}.{}.{}:{}",
        new_ip & IPV4_OCTET_MASK,
        (new_ip >> 8) & IPV4_OCTET_MASK,
        (new_ip >> 16) & IPV4_OCTET_MASK,
        (new_ip >> 24) & IPV4_OCTET_MASK,
        new_port,
    )
    .parse()
    .unwrap_or(current);

    if candidate.ip() == std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
        && current.ip() != std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
    {
        return std::net::SocketAddr::new(current.ip(), new_port);
    }
    candidate
}

fn emit_stage(tx: &EventSender, stage: Stage) {
    let _ = tx.send(AgentEvent::StageChanged { stage });
}

/// Folds every session event into the authoritative state. `event_rx` must be
/// a lossless [`EventSender::subscribe_fold`] stream: a dropped event would
/// leave stale state labeled valid (kuluu-next-r6z).
pub async fn run_event_folder(
    event_rx: crate::event_bus::FoldReceiver,
    state_tx: tokio::sync::watch::Sender<crate::state::SessionState>,
    changes_tx: tokio::sync::mpsc::UnboundedSender<crate::state::EntityChanges>,
) {
    run_event_folder_with_action_receipts(event_rx, state_tx, changes_tx, None).await;
}

/// Folds paired input/output ownership from [`crate::action_receipts::subscribe`].
/// Other inputs must use [`run_event_folder`] without receipt publication.
pub async fn run_event_folder_with_action_receipts(
    mut event_rx: crate::event_bus::FoldReceiver,
    state_tx: tokio::sync::watch::Sender<crate::state::SessionState>,
    changes_tx: tokio::sync::mpsc::UnboundedSender<crate::state::EntityChanges>,
    receipt_tx: Option<crate::action_receipts::ActionReceiptSender>,
) {
    if let Some(sender) = receipt_tx.as_ref() {
        assert_eq!(
            event_rx.source_id,
            Some(sender.source_id()),
            "action receipt input/output ownership mismatch"
        );
    }
    let mut receipts = receipt_tx
        .map(|tx| crate::action_receipts::ActionReceiptPublisher::new(tx, &state_tx.borrow()));
    while let Some(entry) = event_rx.recv_stamped().await {
        let event = entry.event;
        // send_if_modified: only signal watch receivers when the event
        // actually mutated the folded state, so per-frame no-op events
        // (e.g. identical PositionChanged / EntityUpserted resends) do not
        // trigger downstream scene rebuilds (kuluu-p09).
        // Entity-only events stamp the pending sets inside apply_event;
        // drain them here into a batch for the translator's delta path.
        // Anything else that mutates state flags other_changed so the
        // translator falls back to a full snapshot (SceneDelta cannot
        // express clears/evictions of non-entity fields). The send runs
        // inside the fold closure — before watch bumps its version — so
        // a translator that observes this event's state is certain to
        // find its batch already in the channel.
        // kuluu-snapshot/src/lib.rs
        let entity_only = matches!(
            event,
            AgentEvent::EntityUpserted { .. }
                | AgentEvent::EntityRemoved { .. }
                | AgentEvent::PositionChanged { .. }
                | AgentEvent::SelfDrawnPositionChanged { .. }
                | AgentEvent::ForcedMove { .. }
                | AgentEvent::SelfLookUpdated { .. }
                | AgentEvent::EntityPatched { .. }
        );
        let changes_tx = &changes_tx;
        state_tx.send_if_modified(|s| {
            let vitals_ready = s.self_vitals_ready;
            let status_receipt = s.received_self_server_status;
            let mode_receipts = (s.received_self_login_form, s.received_clistatus_main_job);
            let recast_version = s
                .spell_recasts
                .as_ref()
                .map(|value| (value.epoch, value.revision));
            let effects_receipt = s.received_self_status_effects;
            let admission_receipts = (
                s.received_clistatus_jobs,
                s.ability_recasts_received,
                s.received_miscdata_job_operands,
            );
            let pet_ownership = s.pet_ownership_receipt();
            let control_lock = s.control_lock;
            let held_preview = s.self_preview_held;
            let changed = s.apply_event(&event);
            if let Some(receipts) = receipts.as_mut() {
                receipts.observe(&event, s, entry.context_epoch);
            }
            if changed {
                // Self removal can clear scalar receipts and readiness, which an entity delta cannot represent.
                let other_changed = !entity_only
                    || pet_ownership != s.pet_ownership_receipt()
                    || control_lock != s.control_lock
                    || held_preview != s.self_preview_held
                    || vitals_ready != s.self_vitals_ready
                    || status_receipt != s.received_self_server_status
                    || mode_receipts != (s.received_self_login_form, s.received_clistatus_main_job)
                    || effects_receipt != s.received_self_status_effects
                    || admission_receipts
                        != (
                            s.received_clistatus_jobs,
                            s.ability_recasts_received,
                            s.received_miscdata_job_operands,
                        )
                    || recast_version
                        != s.spell_recasts
                            .as_ref()
                            .map(|value| (value.epoch, value.revision));
                let (upserts, removals) = s.take_pending_entities();
                if !upserts.is_empty() || !removals.is_empty() || other_changed {
                    let _ = changes_tx.send(crate::state::EntityChanges {
                        upserts,
                        removals,
                        other_changed,
                    });
                }
            }
            changed
        });
    }
}

/// The s2c opcodes that print a zone-dialog string: TALKNUMWORK2, TALKNUMWORK,
/// TALKNUM, TALKNUMNAME. They differ only in which parameters they carry, so
/// [`emit_zone_message_chat`] handles all four. LSB routes every fishing line
/// through this family (vendor/server/src/map/utils/fishingutils.cpp).
pub(crate) const ZONE_MESSAGE_OPCODES: [u16; 4] = [
    ffxi_proto::map::s2c::TALKNUMWORK2,
    ffxi_proto::map::s2c::TALKNUMWORK,
    ffxi_proto::map::s2c::TALKNUM,
    ffxi_proto::map::s2c::TALKNUMNAME,
];

/// Whether the datagram's held zone-text lines print before this sub-packet.
/// Only chat moves ahead of them: the reference logged the Vorseal wanes line
/// (0x02A) before the wears-off battle message that followed it (0x029)
/// (docs/escha-provider-paired-observations-survey-67d9-p91-20261206.json), and
/// the assist channel's date line (0x02A) before the system message 317 (0x009)
/// (docs/assist-ko-lights-paired-implement-1462-w73-20261222.json). It logged a
/// treasure chest's "You unlock the chest!" (0x02A) before the gil line that
/// followed it (0x053). It logged the Runic Portal's "Confirming <name> Assault
/// orders..." (0x02A) before the first message of the event that the same trigger
/// started (docs/npc-exchange-paired-observations-20261201.json case
/// runic-assault-orders), so the three event starts release the lines too.
fn zone_lines_print_before(opcode: u16) -> bool {
    matches!(
        opcode,
        ffxi_proto::map::s2c::BATTLE_MESSAGE
            | ffxi_proto::map::s2c::BATTLE_MESSAGE2
            | ffxi_proto::map::s2c::MESSAGE
            | ffxi_proto::map::s2c::SYSTEMMES
            | ffxi_proto::map::s2c::EVENT
            | ffxi_proto::map::s2c::EVENTSTR
            | ffxi_proto::map::s2c::EVENTNUM
    )
}

/// One TALKNUM-family message flattened to what rendering a chat line needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ZoneMessage {
    message_index: u16,
    /// The attributed speaker, already resolved against the hide-name flag —
    /// `None` when retail would print the line unattributed (unverified).
    speaker: Option<String>,
    /// The name the dialog string's text params (`{ChocoboName:N}`) resolve
    /// to — the angler on LSB's catch broadcasts. Kept apart from `speaker`:
    /// LSB's fishing constructor sets the hide-name flag precisely because the
    /// dialog string embeds this name itself.
    actor: Option<String>,
    nums: Vec<i32>,
    /// The packet Type's chat-log mode from the shared TALKNUM table. Retail
    /// uses it when the dialog entry carries no log mode of its own.
    /// The retail fallback is unverified.
    chat_mode: u8,
}

/// Whether the reference drops this TALKNUMWORK because its speaker is not
/// loaded. A line with the hide-name flag always prints. A line that shows the
/// speaker prints only when the entity at `ActIndex` is in the entity table
/// with the packet's `UniqueNo`. A line with its own name, the flag byte and no
/// `UniqueNo` needs only an entity at `ActIndex` (static reading of the pinned
/// reference's zone line handler; no live observation).
fn zone_line_speaker_absent(
    opcode: u16,
    body: &[u8],
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    if opcode != ffxi_proto::map::s2c::TALKNUMWORK {
        return false;
    }
    let Ok(t) = decode::TalkNumWork::decode(body) else {
        return false;
    };
    if t.flag != 0 && t.speaker_name().is_some() && t.unique_no == 0 {
        return !kind_cache
            .values()
            .any(|cached| cached.act_index == t.act_index);
    }
    !t.hide_name()
        && !kind_cache
            .get(&t.unique_no)
            .is_some_and(|cached| cached.act_index == t.act_index)
}

/// The largest distance behind the previous datagram's number at which a sub-packet counts as
/// taken. One exactly half the sequence space away is kept, unlike a datagram in
/// [`crate::net_health::is_fresh_server_seq`].
const SUB_PACKET_TAKEN_SPAN: u16 = 0x7FFF;

/// Drops each sub-packet whose number is equal to or behind the last accepted datagram's, the one
/// before this datagram. The reference skips them: FFXiMain retail-2026-11 RVA 0xFA8BB. `None`
/// keeps all, for the first datagram and for the first one of a restarted server sequence.
fn drop_already_taken_sub_packets(
    subs: &mut Vec<framing::SubPacket<'_>>,
    previous_datagram: Option<u16>,
) {
    let Some(previous) = previous_datagram else {
        return;
    };
    subs.retain(|sub| previous.wrapping_sub(sub.sequence) > SUB_PACKET_TAKEN_SPAN);
}

/// Drops the zone lines of one datagram that came before their speaker's own packet. The reference
/// handles sub-packets in arrival order, so such a speaker is not loaded yet. It runs before
/// [`battle_log_mode::log_order`], which puts the lines behind the entity packets.
fn drop_lines_before_their_speaker(
    subs: &mut Vec<framing::SubPacket<'_>>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) {
    use ffxi_proto::map::s2c;
    let mut arrived = Vec::new();
    subs.retain(|sub| {
        if matches!(sub.opcode, s2c::CHAR_PC | s2c::CHAR_NPC) {
            arrived.extend(decode::PosHead::decode(sub.data));
            return true;
        }
        !zone_line_speaker_absent(sub.opcode, sub.data, kind_cache)
            || decode::TalkNumWork::decode(sub.data).is_ok_and(|line| {
                arrived.iter().any(|head| {
                    head.act_index == line.act_index
                        && (line.unique_no == 0 || head.unique_no == line.unique_no)
                })
            })
    });
}

/// Decode one TALKNUM-family body and emit its chat line. Shared by the
/// keepalive receive path and the zone-in flood replay so both honor the
/// never-drop-silently invariant of [`zone_message_chat_line`].
fn emit_zone_message_chat(
    opcode: u16,
    body: &[u8],
    dialog_session: &mut crate::event_dialog::DialogSession,
    zone_id: u16,
    names: &std::collections::HashMap<u32, String>,
    event_tx: &EventSender,
) {
    use ffxi_proto::map::s2c;

    let decoded = match opcode {
        // The reference prints a shop greeting as "Ostalie : ..." although
        // its 0x02A name field is empty: the speaker is then the entity the
        // packet names.
        s2c::TALKNUMWORK => decode::TalkNumWork::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: (!t.hide_name())
                .then(|| {
                    t.speaker_name()
                        .or_else(|| names.get(&t.unique_no).cloned())
                })
                .flatten(),
            actor: t.speaker_name(),
            nums: t.num.to_vec(),
            chat_mode: t.chat_mode(),
        }),
        // 0x036 has no name field. A fishing line has the hide-name flag, and
        // its text names the angler.
        s2c::TALKNUM => decode::TalkNum::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: (!t.hide_name())
                .then(|| names.get(&t.unique_no).cloned())
                .flatten(),
            actor: None,
            nums: Vec::new(),
            chat_mode: t.chat_mode(),
        }),
        s2c::TALKNUMWORK2 => decode::TalkNumWork2::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: t.speaker(|id| names.get(&id).cloned()),
            actor: t.actor_name(),
            nums: t.params().to_vec(),
            chat_mode: t.chat_mode(),
        }),
        s2c::TALKNUMNAME => decode::TalkNumName::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: (!t.hide_name()).then(|| t.actor_name()).flatten(),
            actor: t.actor_name(),
            nums: Vec::new(),
            chat_mode: t.chat_mode(),
        }),
        _ => return,
    };

    use crate::event_dialog::FishingChat;
    match decoded {
        Ok(msg) => {
            tracing::debug!(
                zone = zone_id,
                index = msg.message_index,
                opcode,
                nums = ?msg.nums,
                "zone message"
            );
            // Fishing lines resolve against the DAT-located fishing block,
            // reconciling server/install client-era skew; anything else takes
            // the direct lookup.
            // The reference prints a fishing line in the packet Type's mode, 142 for
            // the refusals and the catch (docs/fishing-branches-paired-observations-20261202.json).
            let mut zone_channel = ChatChannel::GameMessage {
                log_mode: Some(msg.chat_mode),
            };
            let (zone_text, size) =
                match dialog_session.fishing_chat(zone_id, msg.message_index, opcode) {
                    FishingChat::Line { text, offset } => (Some(text), fish_size_of_offset(offset)),
                    // Unresolved: a guess would print another line entirely, so
                    // the text degrades to the placeholder — but the mini-game
                    // bar label keeps the pin-era classification, correct for the
                    // dev stack and era-matched servers.
                    FishingChat::Unresolved => (None, hooked_fish_size(zone_id, msg.message_index)),
                    FishingChat::NotFishing => {
                        let line =
                            dialog_session.zone_chat_text(zone_id, msg.message_index, &msg.nums);
                        if let Some((_, log_mode)) = &line {
                            // A TALKNUM-family entry without a mode of its own takes
                            // the packet Type's mode from the shared table: Type 0 is
                            // 142 (Moogle lease lines, shop greeting, Signet receipt).
                            zone_channel = ChatChannel::GameMessage {
                                log_mode: log_mode.or(Some(msg.chat_mode)),
                            };
                        }
                        (
                            line.map(|(text, _)| text),
                            hooked_fish_size(zone_id, msg.message_index),
                        )
                    }
                };
            if let Some(size) = size {
                let _ = event_tx.send(AgentEvent::FishHookedSize { size });
            }
            let zone_text = zone_text.map(|text| dialog_session.apply_basic_message_gil(text));
            let print_nums = dialog_session.zone_print_nums(&msg.nums);
            for event in zone_message_sounds(zone_text.as_deref(), &print_nums) {
                let _ = event_tx.send(event);
            }
            let _ = event_tx.send(AgentEvent::ChatLine {
                line: zone_message_chat_line(
                    &msg,
                    &print_nums,
                    zone_text,
                    zone_channel,
                    dialog_session.player(),
                    dialog_session.item_wording(),
                ),
            });
        }
        Err(e) => warn_decode_err(opcode, &e),
    }
}

/// The hooked-fish size a zone message announces, if it announces one. LSB
/// pushes this TALKNUM immediately before 0x115, so the mini-game bar is
/// labelled by the time it appears
/// (vendor/server/src/map/utils/fishingutils.cpp `SendHookResponse`).
/// Carries the vendored LSB pin's message-id era; only a degrade path for when
/// the installed dialog DAT cannot be reconciled against that era.
fn hooked_fish_size(zone_id: u16, mes_num: u16) -> Option<crate::state::FishSize> {
    ffxi_proto::fishing_messages::classify(zone_id, mes_num).and_then(fish_size_of_offset)
}

/// The bar label for a resolved FISHMESSAGEOFFSET, if it is one of the two
/// "something caught the hook" lines.
fn fish_size_of_offset(offset: u8) -> Option<crate::state::FishSize> {
    use ffxi_proto::fishing_messages::kind;
    match offset {
        kind::HOOKED_SMALL_FISH => Some(crate::state::FishSize::Small),
        kind::HOOKED_LARGE_FISH => Some(crate::state::FishSize::Large),
        _ => None,
    }
}

/// The sound requests of a zone message's dialog entry, in text order.
fn zone_message_sounds(zone_text: Option<&str>, nums: &[i32]) -> Vec<AgentEvent> {
    ffxi_event::message_sounds(zone_text.unwrap_or_default(), nums)
        .into_iter()
        .map(|se_id| AgentEvent::MessageSound { se_id })
        .collect()
}

/// Render a TALKNUM-family message as a chat line: the zone dialog DAT entry at
/// `message_index` with the packet's params substituted ({Num:N}, {KeyItem:N},
/// {Item:N}). A named speaker prefixes the text with `Name : ` inside the
/// packet's mode, as reference mode 142 lines print it. Degrades to a
/// placeholder on the debug channel when no entry resolves. The player log
/// hides that channel; the developer HUD shows it.
fn zone_message_chat_line(
    msg: &ZoneMessage,
    nums: &[i32],
    zone_text: Option<String>,
    channel: ChatChannel,
    player: &crate::event_dialog::DialogPlayer,
    items: &crate::event_dialog::ItemWording,
) -> ChatLine {
    let speaker = msg.speaker.clone();
    let Some(raw) = zone_text else {
        return ChatLine {
            spans: Vec::new(),
            channel: ChatChannel::Debug,
            sender: speaker.unwrap_or_default(),
            text: format!(
                "[zone message {} — no printable dialog entry; params {:?}]",
                msg.message_index, msg.nums,
            ),
            server_ts: 0,
            relation: None,
            result: None,
            battle: None,
        };
    };

    // The name slots belong to events, so a line outside one reads empty slots.
    let raw = crate::event_dialog::substitute_name_slots(raw, nums, &Default::default());
    // The concierge's records belong to its event too.
    let raw = crate::event_dialog::substitute_concierge_names(raw, nums, &[]);

    // Item names stay their own span so the HUD can colour them apart, the
    // fished-up catch included. Unverified lead (untracked note
    // treasure-pool-chat.md): does the reference colour the name on every line
    // that substitutes one?
    let substituted = crate::event_dialog::substitute_title_names(
        crate::event_dialog::substitute_nums(
            crate::event_dialog::substitute_text_params(
                crate::event_dialog::substitute_names(
                    crate::event_dialog::substitute_line_string(
                        ffxi_event::clean_log_line(&raw, nums),
                        msg.actor.as_deref(),
                    ),
                    player,
                    speaker.as_deref(),
                ),
                // A string slot that no packet filled prints nothing.
                Some(msg.actor.as_deref().unwrap_or_default()),
            ),
            nums,
        ),
        nums,
        items,
    );
    let substituted = crate::event_dialog::substitute_spell_names(substituted, nums, items);
    let substituted = crate::event_dialog::substitute_numbered_names(substituted, player);
    let spans: Vec<crate::state::ChatSpan> =
        crate::event_dialog::spanned_entity_names(&substituted, nums, items)
            .into_iter()
            .map(|s| crate::state::ChatSpan {
                text: s.text,
                kind: match s.kind {
                    ffxi_dat::sysmes::SpanKind::Text => crate::state::ChatSpanKind::Text,
                    ffxi_dat::sysmes::SpanKind::Item => crate::state::ChatSpanKind::Item,
                    ffxi_dat::sysmes::SpanKind::KeyItem => crate::state::ChatSpanKind::KeyItem,
                    ffxi_dat::sysmes::SpanKind::Objective => crate::state::ChatSpanKind::Objective,
                },
            })
            .collect();
    let mut spans = split_color_spans(spans);
    if let Some(name) = speaker.as_deref().filter(|name| !name.is_empty()) {
        let prefix = format!("{name} : ");
        match spans.first_mut() {
            Some(first) if first.kind == crate::state::ChatSpanKind::Text => {
                first.text.insert_str(0, &prefix);
            }
            _ => spans.insert(
                0,
                crate::state::ChatSpan {
                    text: prefix,
                    kind: crate::state::ChatSpanKind::Text,
                },
            ),
        }
    }

    ChatLine::spanned(channel, spans)
}

/// The span kind that text colour `code` draws. Codes 2 and 3 are the colours of
/// item and key item names, and code 5 is the keyword colour.
fn text_color_span(code: u8) -> Option<crate::state::ChatSpanKind> {
    use crate::state::ChatSpanKind;
    match code {
        2 => Some(ChatSpanKind::Item),
        3 => Some(ChatSpanKind::KeyItem),
        5 => Some(ChatSpanKind::Highlight),
        _ => None,
    }
}

/// Takes the colour marks out of a zone line and makes each run of a colour in
/// [`text_color_span`] a span of that kind. A run lasts until the next mark, and a name keeps its
/// own colour inside it (docs/assist-ko-lights-paired-implement-1462-w73-20261222.json).
fn split_color_spans(spans: Vec<crate::state::ChatSpan>) -> Vec<crate::state::ChatSpan> {
    use crate::state::{ChatSpan, ChatSpanKind};
    let mut out: Vec<ChatSpan> = Vec::with_capacity(spans.len());
    let mut kind = ChatSpanKind::Text;
    for span in spans {
        if span.kind != ChatSpanKind::Text {
            out.push(span);
            continue;
        }
        let mut rest = span.text.as_str();
        while !rest.is_empty() {
            let mark = rest
                .char_indices()
                .find_map(|(at, c)| Some((at, c, ffxi_event::text_color_code(c)?)));
            let (run, after) = match mark {
                Some((at, c, _)) => (&rest[..at], &rest[at + c.len_utf8()..]),
                None => (rest, ""),
            };
            if !run.is_empty() {
                out.push(ChatSpan {
                    text: run.to_string(),
                    kind,
                });
            }
            if let Some((_, _, code)) = mark {
                kind = text_color_span(code).unwrap_or(ChatSpanKind::Text);
            }
            rest = after;
        }
    }
    out
}

/// The vocabulary wording for a system message the install does not word. An
/// id neither table knows has no line to show, so it becomes a diagnostic.
fn build_system_message_line(m: decode::SystemMessage) -> ChatLine {
    match ffxi_vocab::msg_system::lookup(m.message_id) {
        Some(raw) => ChatLine::plain(
            ChatChannel::System,
            "<server>",
            substitute_system_placeholders(raw, m.para, m.para2),
        ),
        None => {
            tracing::warn!(msg_id = m.message_id, "system message without a known text");
            ChatLine::client_diagnostic(format!(
                "[system] msg #{} para={},{}",
                m.message_id, m.para, m.para2
            ))
        }
    }
}

fn substitute_system_placeholders(raw: &str, para: u32, para2: u32) -> String {
    let p = para.to_string();
    let mut s = raw.to_string();
    for tag in [
        "<seconds>",
        "<number>",
        "<param>",
        "<value>",
        "<amount>",
        "<n>",
        "<gil>",
    ] {
        s = s.replace(tag, &p);
    }
    if s.contains("<number2>") {
        s = s.replace("<number2>", &para2.to_string());
    }
    s
}

fn decode_event_0x032(data: &[u8]) -> Option<crate::state::DialogState> {
    if data.len() < 16 {
        return None;
    }
    let unique_no = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let act_index = u16::from_le_bytes(data[4..6].try_into().unwrap());
    let event_num = u16::from_le_bytes(data[6..8].try_into().unwrap());
    let event_para = u16::from_le_bytes(data[8..10].try_into().unwrap());
    let mode = u16::from_le_bytes(data[10..12].try_into().unwrap());
    let event_num2 = u16::from_le_bytes(data[12..14].try_into().unwrap());
    let event_para2 = u16::from_le_bytes(data[14..16].try_into().unwrap());
    Some(crate::state::DialogState {
        event_id: ((unique_no as u64) << 16 | event_num as u64) as u32,
        npc_id: unique_no,
        npc_name: None,
        act_index,
        event_num,
        event_para,
        mode,
        event_num2,
        event_para2,
        strings: Vec::new(),
        nums: Vec::new(),
        prompt: None,
        choices: Vec::new(),
        text_entry: false,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: None,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        appended_from: 0,
        continues_message: false,
        placement: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        item_row_data: Vec::new(),
        item_card: None,
        maze_view: None,
        choice_item_tags: Vec::new(),
        prompt_item_tag: None,
        choice_colors: Vec::new(),
        prompt_colors: Vec::new(),
        log_mode: None,
        query_serial: 0,
    })
}

/// The s2c 0x033 `Mode` bit under which the packet's eight numbers are read.
const EVENT_STR_MODE_HAS_NUMS: u16 = 0x0008;

fn decode_event_0x033(data: &[u8]) -> Option<crate::state::DialogState> {
    if data.len() < 108 {
        return None;
    }
    let unique_no = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let act_index = u16::from_le_bytes(data[4..6].try_into().unwrap());
    let event_num = u16::from_le_bytes(data[6..8].try_into().unwrap());
    let event_para = u16::from_le_bytes(data[8..10].try_into().unwrap());
    let mode = u16::from_le_bytes(data[10..12].try_into().unwrap());

    let mut strings: Vec<String> = (0..4)
        .map(|i| {
            let off = 12 + i * 16;
            trim_nul_string(&data[off..off + 16])
        })
        .collect();
    while strings.last().map(String::is_empty).unwrap_or(false) {
        strings.pop();
    }

    // Without the flag the reference copies no numbers, and its event end has
    // cleared the eight params, so they read zero
    // (docs/title-changer-event-research-20261202.md,
    // docs/dremi-query-menu-mask-research-20261202.md).
    let carries_nums = mode & EVENT_STR_MODE_HAS_NUMS != 0;
    let nums: Vec<i32> = (0..8)
        .map(|i| {
            let off = 76 + i * 4;
            if carries_nums {
                i32::from_le_bytes(data[off..off + 4].try_into().unwrap())
            } else {
                0
            }
        })
        .collect();

    Some(crate::state::DialogState {
        event_id: ((unique_no as u64) << 16 | event_num as u64) as u32,
        npc_id: unique_no,
        npc_name: None,
        act_index,
        event_num,
        event_para,
        mode,

        event_num2: 0,
        event_para2: 0,
        strings,
        nums,
        prompt: None,
        choices: Vec::new(),
        text_entry: false,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: None,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        appended_from: 0,
        continues_message: false,
        placement: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        item_row_data: Vec::new(),
        item_card: None,
        maze_view: None,
        choice_item_tags: Vec::new(),
        prompt_item_tag: None,
        choice_colors: Vec::new(),
        prompt_colors: Vec::new(),
        log_mode: None,
        query_serial: 0,
    })
}

fn decode_event_0x034(data: &[u8]) -> Option<crate::state::DialogState> {
    if data.len() < 48 {
        return None;
    }
    let unique_no = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let nums: Vec<i32> = (0..8)
        .map(|i| {
            let off = 4 + i * 4;
            i32::from_le_bytes(data[off..off + 4].try_into().unwrap())
        })
        .collect();
    let act_index = u16::from_le_bytes(data[36..38].try_into().unwrap());
    let event_num = u16::from_le_bytes(data[38..40].try_into().unwrap());
    let event_para = u16::from_le_bytes(data[40..42].try_into().unwrap());
    let mode = u16::from_le_bytes(data[42..44].try_into().unwrap());
    let event_num2 = u16::from_le_bytes(data[44..46].try_into().unwrap());
    let event_para2 = u16::from_le_bytes(data[46..48].try_into().unwrap());
    Some(crate::state::DialogState {
        event_id: ((unique_no as u64) << 16 | event_num as u64) as u32,
        npc_id: unique_no,
        npc_name: None,
        act_index,
        event_num,
        event_para,
        mode,
        event_num2,
        event_para2,
        strings: Vec::new(),
        nums,
        prompt: None,
        choices: Vec::new(),
        text_entry: false,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: None,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        appended_from: 0,
        continues_message: false,
        placement: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        item_row_data: Vec::new(),
        item_card: None,
        maze_view: None,
        choice_item_tags: Vec::new(),
        prompt_item_tag: None,
        choice_colors: Vec::new(),
        prompt_colors: Vec::new(),
        log_mode: None,
        query_serial: 0,
    })
}

/// An [`EventTrigger`] from an event-trigger packet (0x32/0x33/0x34), reusing the
/// raw decoders. `npc_name` is left for the caller, which owns the name caches.
///
/// The event id the client runs is `EventPara` (`dialog.event_para`), NOT
/// `EventNum` — LSB sets `EventNum = PChar->getZone()` and `EventPara =
/// eventInfo->eventId` (vendor/server/src/map/packets/s2c/0x032_event.cpp,
/// 0x034_eventnum.cpp). The same `EventPara` is what the server validates on the
/// 0x05B EVENT_END (`isInEvent(EventPara)`).
///
/// `EventNum2` selects the tables ([`crate::event_dialog::event_table_id`]).
/// 0x033 has no such field and the reference passes `EventNum` for it.
fn event_trigger(sub: &framing::SubPacket<'_>) -> Option<EventTrigger> {
    use ffxi_proto::map::s2c;
    let dialog = match sub.opcode {
        s2c::EVENT => decode_event_0x032(sub.data)?,
        s2c::EVENTSTR => decode_event_0x033(sub.data)?,
        s2c::EVENTNUM => decode_event_0x034(sub.data)?,
        _ => return None,
    };
    Some(EventTrigger {
        event_zone: dialog.event_num,
        mode: dialog.mode,
        table_id: crate::event_dialog::event_table_id(
            dialog.event_num,
            if sub.opcode == s2c::EVENTSTR {
                dialog.event_num
            } else {
                dialog.event_num2
            },
        ),
        unique_no: dialog.npc_id,
        act_index: dialog.act_index,
        event_id: dialog.event_para,
        params: dialog.nums,
        npc_name: None,
    })
}

/// The trigger of the zone-in event in s2c 0x00A, which the player owns.
fn zone_in_event_trigger(
    event: decode::ZoneInEvent,
    self_char_id: u32,
    act_index: u16,
) -> EventTrigger {
    EventTrigger {
        event_zone: event.event_num,
        mode: event.event_mode,
        table_id: crate::event_dialog::event_table_id(event.event_num, event.event_no),
        unique_no: self_char_id,
        act_index,
        event_id: event.event_para,
        params: Vec::new(),
        npc_name: None,
    }
}

/// The four 16-byte strings of an s2c 0x033 trigger, which fill the event
/// string slots before its first step; `None` for the other triggers.
fn event_start_strings(sub: &framing::SubPacket<'_>) -> Option<[[u8; 16]; 4]> {
    const STRINGS_AT: usize = 12;
    const STRING_LEN: usize = 16;
    if sub.opcode != ffxi_proto::map::s2c::EVENTSTR || sub.data.len() < STRINGS_AT + 4 * STRING_LEN
    {
        return None;
    }
    Some(std::array::from_fn(|i| {
        let at = STRINGS_AT + i * STRING_LEN;
        sub.data[at..at + STRING_LEN].try_into().unwrap()
    }))
}

/// [`event_trigger`] with the speaker name taken from the name caches.
fn named_event_trigger(
    sub: &framing::SubPacket<'_>,
    name_cache: &std::collections::HashMap<u32, String>,
    npc_name_resolver: &mut NpcNameResolver,
) -> Option<EventTrigger> {
    let mut trigger = event_trigger(sub)?;
    let unique_no = trigger.unique_no;
    trigger.npc_name = name_cache.get(&unique_no).cloned().or_else(|| {
        npc_name_resolver
            .lookup(unique_no)
            .map(|s| s.replace('_', " "))
    });
    Some(trigger)
}

/// The longest a player-driven session holds a zone-in event for the viewer's arrival report.
/// The reference loaded for 30 to 45 s on a loaded host before its docking cutscene
/// (`docs/trial-goldens/zone-arrival-ferry-selbina-impl-cc-w-n4-20261213.json`).
const ZONE_IN_EVENT_HOLD_MAX: std::time::Duration = std::time::Duration::from_secs(75);

/// The longest the reference holds a loaded zone-in event for the King NPCs that the 0x00A
/// `SendCount` names: 600 ticks of 1/60 s
/// (docs/windurst-opening-367-start-gate-implement-084c-w719-20261226.json).
const ZONE_IN_KING_NPC_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The holds of a zone that opened in an event. A player-driven session holds the
/// 0x00A zone-in event, and any event a 0x032, 0x033 or 0x034 starts before the arrival is ready,
/// so that none runs under the load screen. The Manaclipper arrival is two chained events: event 12
/// only places the player, and event 10 is the cutscene. A headless session never waits, and the
/// wait ends at [`ZONE_IN_EVENT_HOLD_MAX`].
#[derive(Default)]
struct ZoneInHold {
    /// This zone's 0x00A carried a zone-in event.
    arrival_event: bool,
    /// [`AgentCommand::ZoneArrivalReady`] came.
    arrival_ready: bool,
    /// [`AgentCommand::ZoneInPlacementRelease`] came.
    placement_released: bool,
    /// When the first load was held.
    since: Option<std::time::Instant>,
    /// When the King NPC wait began.
    king_since: Option<std::time::Instant>,
    /// The zone-in load has not begun its participant walk.
    walk_held: bool,
}

impl ZoneInHold {
    /// Whether a participant load that is ready to begin still waits. `zone_in_load` marks the load
    /// of the 0x00A event itself. The placement release lets that load run, and any load while the
    /// player has no position yet, since only an event can then set one.
    fn holds(&mut self, zone_in_load: bool, player_driven: bool, unplaced: bool) -> bool {
        let placing = self.placement_released && (zone_in_load || unplaced);
        if !self.arrival_event || !player_driven || self.arrival_ready || placing {
            return false;
        }
        self.since
            .get_or_insert_with(std::time::Instant::now)
            .elapsed()
            < ZONE_IN_EVENT_HOLD_MAX
    }

    /// Whether SendResRdy and the position wait. `zone_in_load` marks a queued load of the 0x00A
    /// event; a dropped load leaves nothing to wait for.
    fn withholds_spawn_requests(&self, zone_in_load: bool) -> bool {
        zone_in_load && self.walk_held
    }

    /// Whether the zone-in load still waits for King NPCs, once the viewer's arrival no longer
    /// holds it. LSB names one King NPC and marks none, so each of its zone-in events runs the
    /// whole wait.
    fn awaits_king_npcs(&mut self, expected: u16, seen: usize) -> bool {
        seen < usize::from(expected)
            && self
                .king_since
                .get_or_insert_with(std::time::Instant::now)
                .elapsed()
                < ZONE_IN_KING_NPC_WAIT
    }
}

/// Starts the King NPC count of a new zone. The fade-in waits for the 0x00A `SendCount`
/// only without a zone-in event, whose script owns the fade
/// (docs/charts/zone-change-timing.md).
fn reset_arrival_gate(mog: &mut SelfMogState, login: &decode::ServerLogin) {
    let ungated = login
        .myroom
        .is_some_and(|room| room.map_number == decode::ServerLoginMyroom::MYROOM_UNGATED_ARRIVAL);
    mog.zone_in_king_npcs.clear();
    mog.arrival_send_count = if login.zone_in_event.is_some() || ungated {
        0
    } else {
        login.send_count
    };
}

/// Publishes the King NPCs that the viewer's fade-in still waits for. It must follow
/// [`AgentEvent::ZoneChanged`], which clears the last zone's count.
fn publish_arrival_entities(mog: &SelfMogState, event_tx: &EventSender) {
    if mog.arrival_send_count == 0 {
        return;
    }
    let seen = u16::try_from(mog.zone_in_king_npcs.len()).unwrap_or(u16::MAX);
    let _ = event_tx.send(AgentEvent::ArrivalEntitiesAwaited {
        remaining: mog.arrival_send_count.saturating_sub(seen),
    });
}

fn note_king_npc(mog: &mut SelfMogState, act_index: u16, event_tx: &EventSender) {
    if mog.zone_in_king_npcs.insert(act_index) {
        publish_arrival_entities(mog, event_tx);
    }
}

/// Whether `pos` is the origin a LOGIN leaves the player at when an event has to place it.
fn is_unplaced(pos: Vec3) -> bool {
    const EPS: f32 = 1e-2;
    pos.x.abs() <= EPS && pos.y.abs() <= EPS && pos.z.abs() <= EPS
}

/// GP_SERV_COMMAND_SHOP_OPEN, vendor/server/src/map/packets/s2c/0x03e_shop_open.h:
/// ShopListNum u16, padding u16. Announces how many rows the SHOP_LIST packets
/// that follow will carry.
fn decode_shop_open(data: &[u8]) -> Option<u16> {
    const BODY_LEN: usize = 2;
    if data.len() < BODY_LEN {
        return None;
    }
    Some(u16::from_le_bytes(data[0..2].try_into().unwrap()))
}

/// One s2c 0x03C page: its `ShopItemOffsetIndex`, whether it is the final page,
/// and the rows it carries.
/// vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp
struct ShopListPage {
    offset_index: u16,
    last: bool,
    rows: Vec<ShopItem>,
}

/// GP_SERV_COMMAND_SHOP_LIST Flags bit 0 marks the final page. LSB sends 0x00
/// while more are coming and 0x89 on the last
/// (vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp).
const SHOP_LIST_FLAG_LAST: u8 = 0x01;

/// GP_SERV_COMMAND_SHOP_LIST: ShopItemOffsetIndex u16, Flags u8, padding u8,
/// then 12-byte rows: Price u32, ItemNo u16, ShopIndex u8, padding u8, Skill
/// u16, GuildInfo u16 (vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp).
///
/// Each row goes into the table at its own ShopIndex byte; the reference
/// handler copies every row verbatim and never reads ShopItemOffsetIndex
/// (docs/census/packet-handlers.json, 0x03C). A short final page pads with an all-zero row, which decodes
/// like any other and clears slot 0.
fn decode_shop_list(data: &[u8]) -> Option<ShopListPage> {
    const HEADER_LEN: usize = 4;
    const ROW_LEN: usize = 12;
    if data.len() < HEADER_LEN {
        return None;
    }
    let offset_index = u16::from_le_bytes(data[0..2].try_into().unwrap());
    let flags = data[2];
    let row_bytes = &data[HEADER_LEN..];
    let row_count = row_bytes.len() / ROW_LEN;
    let mut rows = Vec::with_capacity(row_count);
    for i in 0..row_count {
        let off = i * ROW_LEN;
        let row = &row_bytes[off..off + ROW_LEN];
        rows.push(ShopItem {
            price: u32::from_le_bytes(row[0..4].try_into().unwrap()),
            item_no: u16::from_le_bytes(row[4..6].try_into().unwrap()),
            shop_index: row[6],
            skill: u16::from_le_bytes(row[8..10].try_into().unwrap()),
            guild_info: u16::from_le_bytes(row[10..12].try_into().unwrap()),
        });
    }
    Some(ShopListPage {
        offset_index,
        last: flags & SHOP_LIST_FLAG_LAST != 0,
        rows,
    })
}

/// Fold one 0x03C page into the open shop by each row's ShopIndex, so a page
/// may arrive out of order and a shop wider than one packet lists in full. A
/// row past the reference client's fixed table (`SHOP_TABLE_CAPACITY`) is
/// dropped; a zero-ItemNo row clears its slot.
/// vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp
fn merge_shop_page(shop: &mut ShopState, page: ShopListPage) {
    shop.offset_index = page.offset_index;
    shop.complete = page.last;
    for row in page.rows {
        if row.shop_index as usize >= crate::state::SHOP_TABLE_CAPACITY {
            continue;
        }
        if row.item_no == 0 {
            shop.items.retain(|it| it.shop_index != row.shop_index);
            continue;
        }
        match shop
            .items
            .iter_mut()
            .find(|it| it.shop_index == row.shop_index)
        {
            Some(existing) => *existing = row,
            None => shop.items.push(row),
        }
    }
    shop.items.sort_by_key(|it| it.shop_index);
}

/// One decoded s2c 0x03D. `sale_type` 0 answers a SHOP_SELL_REQ appraisal;
/// any other value reports a completed sale of `count` units from the
/// inventory slot `item_index`.
#[derive(Debug, PartialEq, Eq)]
struct ShopSell {
    price: u32,
    item_index: u8,
    sale_type: u8,
    count: u32,
}

/// GP_SERV_COMMAND_SHOP_SELL, vendor/server/src/map/packets/s2c/0x03d_shop_sell.h:
/// Price u32, PropertyItemIndex u8, Type u8, padding u16, Count u32. The
/// reference handler stores Type and dispatches on it: 0 shows the appraisal
/// price, and any other Type prints the shop sale line for the item in the
/// named inventory slot (docs/census/packet-handlers.json, 0x03D).
fn decode_shop_sell(data: &[u8]) -> Option<ShopSell> {
    const BODY_LEN: usize = 12;
    if data.len() < BODY_LEN {
        return None;
    }
    Some(ShopSell {
        price: u32::from_le_bytes(data[0..4].try_into().unwrap()),
        item_index: data[4],
        sale_type: data[5],
        count: u32::from_le_bytes(data[8..12].try_into().unwrap()),
    })
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

use ffxi_vocab::vana_time::VANA_EPOCH_UNIX;

/// The server's Vana'diel timestamp, anchored to the last 0x00A LOGIN GameTime.
///
/// The server clock can lead or lag the local wall clock by a long time.
/// Status icon timestamps are relative to the server clock.
#[derive(Default)]
struct ServerVanaClock {
    anchor: Option<(u32, std::time::Instant)>,
}

impl ServerVanaClock {
    fn sync(&mut self, game_time: u32, at: std::time::Instant) {
        self.anchor = Some((game_time, at));
    }

    /// Returns the wall-clock estimate before the first LOGIN.
    fn now(&self, at: std::time::Instant) -> u32 {
        match self.anchor {
            Some((game_time, synced)) => {
                game_time.wrapping_add(at.saturating_duration_since(synced).as_secs() as u32)
            }
            None => now_unix_secs().saturating_sub(VANA_EPOCH_UNIX) as u32,
        }
    }
}

// vendor/server/src/map/packets/s2c/0x063_miscdata_status_icons.cpp:
// timestamp = (remaining_seconds + vanadiel_timestamp()) * 60, u32-wrapping;
// 0x7FFFFFFF marks a no-timer (permanent) effect. Recover absolute Unix expiry,
// returning 0 for a permanent effect and the present for an expired one: the reference pulses an
// icon with 15 s or less left, also after the time ran out. The difference is signed, as in the
// reference, so a timestamp behind the client clock has expired. A timestamp that
// resolves past MAX_STATUS_TIMER_SECS (a server packet overflow writes icon ids
// into the first timestamp) clamps to the cap, as the reference's "99h" shows.
fn status_icon_expiry_unix(timestamp: u32, vana_now: u32, now_unix: u64) -> u32 {
    const NO_TIMER: u32 = 0x7FFF_FFFF;
    if timestamp == 0 || timestamp == NO_TIMER {
        return 0;
    }
    let remaining_60ths = timestamp.wrapping_sub(vana_now.wrapping_mul(60)) as i32;
    let remaining = (remaining_60ths.max(0) as u32 / 60).min(kuluu_snapshot::MAX_STATUS_TIMER_SECS);
    (now_unix + remaining as u64) as u32
}

fn decode_miscdata_status_icons(
    data: &[u8],
    vana_now: u32,
    now_unix: u64,
) -> Option<Vec<(u16, u32)>> {
    const TYPE_OFFSET: usize = 0;
    const ICONS_OFFSET: usize = 4;
    const ICONS_COUNT: usize = 32;
    const ICONS_BYTES: usize = ICONS_COUNT * 2;
    const TS_OFFSET: usize = ICONS_OFFSET + ICONS_BYTES;
    // vendor/server/src/map/packets/s2c/0x063_miscdata_status_icons.h GP_SERV_COMMAND_MISCDATA::STATUS_ICONS
    const KIND_STATUS_ICONS: u16 = 0x0009;

    if data.len() < ICONS_OFFSET + ICONS_BYTES {
        return None;
    }
    let kind = u16::from_le_bytes(data[TYPE_OFFSET..TYPE_OFFSET + 2].try_into().unwrap());
    if kind != KIND_STATUS_ICONS {
        return None;
    }
    let mut slots = Vec::with_capacity(ICONS_COUNT);
    for i in 0..ICONS_COUNT {
        let off = ICONS_OFFSET + i * 2;
        let icon = u16::from_le_bytes(data[off..off + 2].try_into().unwrap());
        let ts_off = TS_OFFSET + i * 4;
        let timestamp = if data.len() >= ts_off + 4 {
            u32::from_le_bytes(data[ts_off..ts_off + 4].try_into().unwrap())
        } else {
            0
        };
        slots.push((icon, status_icon_expiry_unix(timestamp, vana_now, now_unix)));
    }
    Some(slots)
}

/// The occupied slots of a [`decode_miscdata_status_icons`] answer, in the earlier event form.
fn status_icons_event(slots: &[(u16, u32)]) -> AgentEvent {
    // The server fills an unused slot with this id.
    const PLACEHOLDER: u16 = 0x00FF;
    let (icons, expiries) = slots
        .iter()
        .filter(|&&(icon, _)| icon != 0 && icon != PLACEHOLDER)
        .copied()
        .unzip();
    AgentEvent::StatusIconsUpdated { icons, expiries }
}

// vendor/server/src/map/packets/s2c/0x119_abil_recast.h recasttimer_t: Timer
// (remaining seconds) and TimerId (recast group id) per entry, at the offsets
// ffxi_proto::decode::AbilRecast pins to the header. Returns (recast_id,
// absolute Unix expiry) for entries still running.
fn decode_abil_recast(data: &[u8]) -> Vec<(u16, u32)> {
    use ffxi_proto::decode::AbilRecast;
    let now_unix = kuluu_snapshot::recast_now_unix();
    let mut out = Vec::new();
    for i in 0..AbilRecast::ENTRY_COUNT {
        let off = i * AbilRecast::ENTRY_STRIDE;
        if data.len() < off + AbilRecast::ENTRY_STRIDE {
            break;
        }
        let timer = u16::from_le_bytes(
            data[off + AbilRecast::TIMER_OFFSET..off + AbilRecast::TIMER_OFFSET + 2]
                .try_into()
                .unwrap(),
        );
        let timer_id = data[off + AbilRecast::TIMER_ID_OFFSET] as u16;
        if timer == 0 {
            continue;
        }
        out.push((timer_id, now_unix.saturating_add(timer as u32)));
    }
    let mount = data
        .get(AbilRecast::MOUNT_RECAST_OFFSET..AbilRecast::MOUNT_RECAST_OFFSET + 4)
        .and_then(|word| word.try_into().ok())
        .map_or(0, u32::from_le_bytes);
    if mount != 0 {
        out.push((
            AbilRecast::MOUNT_RECAST_GROUP,
            now_unix.saturating_add(mount),
        ));
    }
    out
}

// vendor/server/src/map/packets/s2c/0x119_abil_recast.cpp writes `Calc2` as a
// signed 16-bit number: the change of a charge group's full recharge time. The
// reference reads it so
// (docs/runsheets/charge-time-reductions-survey-b64a-w51.md).
fn decode_abil_charge_adjustments(data: &[u8]) -> Vec<(u16, i16)> {
    use ffxi_proto::decode::AbilRecast;
    data.as_chunks::<{ AbilRecast::ENTRY_STRIDE }>()
        .0
        .iter()
        .take(AbilRecast::ENTRY_COUNT)
        .filter_map(|entry| {
            let timer = u16::from_le_bytes([
                entry[AbilRecast::TIMER_OFFSET],
                entry[AbilRecast::TIMER_OFFSET + 1],
            ]);
            let adjustment = i16::from_le_bytes([
                entry[AbilRecast::CALC2_OFFSET],
                entry[AbilRecast::CALC2_OFFSET + 1],
            ]);
            (timer != 0 && adjustment != 0)
                .then_some((u16::from(entry[AbilRecast::TIMER_ID_OFFSET]), adjustment))
        })
        .collect()
}

/// The event tick's drive of an active scene: the readiness update owed by an
/// earlier tick's initialization, or the carry of a timed wait (0x1C/0x6F).
/// An event that the participant load began on this tick runs only its
/// initialization update, so its first selected dispatch waits for the next
/// event tick (docs/event-global-init-observations.json readiness_handoff).
async fn drive_event_tick(
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    dialog_session: &mut crate::event_dialog::DialogSession,
    ctx: &mut MapConnectionContext,
    event_tx: &EventSender,
    began_this_tick: bool,
) -> Result<()> {
    if began_this_tick {
        return Ok(());
    }
    let Some(step) = event_transport::prepare(
        dialog_session,
        event_transport::Drive::Tick(EVENT_TICK_PERIOD.as_secs_f32()),
        ctx.current_zone_id,
        &ctx.pending_event_end,
        sub_seq,
        &mut ctx.self_pos,
        event_tx,
    ) else {
        return Ok(());
    };
    let (advance, cues, dialogs) = step
        .send(
            map,
            server_last_seq,
            dialog_session,
            &mut ctx.pending_event_end,
        )
        .await?;
    publish_event_step(advance, cues, dialogs, ctx, dialog_session, event_tx);
    Ok(())
}

/// Publish one sent event step as the session tick does: cues, queued dialogs,
/// a dismissed frame, then the step's frame or end.
fn publish_event_step(
    advance: crate::event_dialog::Advance,
    cues: Vec<crate::event_dialog::ResolvedCue>,
    dialogs: Vec<crate::state::DialogState>,
    ctx: &mut MapConnectionContext,
    dialog_session: &mut crate::event_dialog::DialogSession,
    event_tx: &EventSender,
) {
    for cue in cues {
        ctx.cutscene.push(cue, event_tx);
    }
    publish_event_dialogs(
        dialogs,
        event_tx,
        &ctx.cutscene,
        &ctx.target_cache,
        &ctx.name_cache,
        dialog_session.item_wording(),
    );
    if dialog_session.take_frame_closed() {
        let _ = event_tx.send(AgentEvent::DialogDismissed);
    }
    match advance {
        crate::event_dialog::Advance::Frame(mut dialog) => {
            attribute_event_speaker(
                &mut dialog,
                &ctx.cutscene,
                &ctx.target_cache,
                &ctx.name_cache,
            );
            emit_event_speech_to_chat(event_tx, &dialog, dialog_session.item_wording());
            let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
        }
        crate::event_dialog::Advance::Ended { error, .. } => {
            // A stalled or stopped event ends with its cancel
            // line in chat and the scope closed as a cancel.
            let stalled = error.is_some();
            if let Some(line) = error {
                let _ = event_tx.send(AgentEvent::Error { message: line });
            }
            ctx.cutscene.end(
                if stalled {
                    crate::event_dialog::EventSessionExit::Cancelled
                } else {
                    crate::event_dialog::EventSessionExit::ScriptEnded
                },
                event_tx,
            );
            let _ = event_tx.send(AgentEvent::EventEnded);
        }
        crate::event_dialog::Advance::Waiting => {}
    }
}

/// Attribute a VM frame to its speaker for the dialog header and chat. The
/// speaker's name is the one an event script last gave that actor (0xB5 case
/// 0), else the entity's own name. A speakerless frame (retail's no-speaker
/// lines) stays blank. An unresolvable index prints "???", retail's
/// missing-entity speaker (research/XiEvents/OpCodes/0x001D.md, Bead
/// kuluu-next-yxn4.13 notes).
/// Both retail behaviours are unverified (research/XiEvents).
fn attribute_event_speaker(
    dialog: &mut crate::state::DialogState,
    cutscene: &crate::event_dialog::CutsceneScope,
    target_cache: &std::collections::HashMap<u16, u32>,
    name_cache: &std::collections::HashMap<u32, String>,
) {
    let resolved = dialog.speaker_index.and_then(|idx| {
        cutscene.speaker_name(idx).or_else(|| {
            target_cache
                .get(&idx)
                .and_then(|id| name_cache.get(id))
                .map(String::as_str)
        })
    });
    dialog.npc_name = match resolved {
        Some(name) => Some(name.to_string()),
        None => Some(match dialog.speaker_index {
            Some(_) => "???".to_string(),
            None => String::new(),
        }),
    };
}

fn publish_event_dialogs(
    dialogs: Vec<crate::state::DialogState>,
    events: &EventSender,
    cutscene: &crate::event_dialog::CutsceneScope,
    targets: &std::collections::HashMap<u16, u32>,
    names: &std::collections::HashMap<u32, String>,
    items: &crate::event_dialog::ItemWording,
) {
    for mut dialog in dialogs {
        attribute_event_speaker(&mut dialog, cutscene, targets, names);
        emit_event_speech_to_chat(events, &dialog, items);
        let _ = events.send(AgentEvent::EventDialog { dialog });
    }
}

/// Copy an NPC's event *speech* (a VM message frame — `prompt` set, no `choices`)
/// into the chat log, the way retail mirrors event dialogue there. Menus (which
/// carry `choices`) are interactive-only and not logged.
/// That retail mirrors it this way is unverified.
fn emit_event_speech_to_chat(
    event_tx: &EventSender,
    dialog: &crate::state::DialogState,
    items: &crate::event_dialog::ItemWording,
) {
    // A text-entry prompt is the input bar's label, not speech: the
    // reference does not log it.
    if !dialog.choices.is_empty() || dialog.text_entry {
        return;
    }
    let Some(shown) = dialog.prompt.as_ref() else {
        return;
    };
    // A segment added to the rows already logged logs alone.
    let from = dialog.appended_from as usize;
    let from = if shown.is_char_boundary(from) {
        from
    } else {
        0
    };
    let text = &shown[from..];
    // Shift by the offset in use, which is 0 when `appended_from` did not fit the text.
    let shift = from as u32;
    let colors: Vec<_> = dialog
        .prompt_colors
        .iter()
        .filter(|run| run.end > shift)
        .map(|run| kuluu_snapshot::ChoiceColorRun {
            start: run.start.saturating_sub(shift),
            end: run.end - shift,
            code: run.code,
        })
        .collect();
    let mut spans = event_speech_spans(text, &dialog.nums, items, &colors);
    let log_mode = dialog.log_mode.map(std::num::NonZeroU8::get);
    let sender = dialog.npc_name.clone().unwrap_or_default();
    let mut text = text.to_string();
    // A game message draws its text alone, so the speaker name goes inside it.
    // The reference joins the name to the whole message before it cuts the
    // message at its prompt codes, so only the first segment carries it
    // (docs/event-dialog-continuation-and-text-codes-implement-084c-w69-20261224.json).
    // A speaker whose name is empty keeps the separator; a line with no speaker has none.
    let has_speaker = !sender.is_empty() || dialog.speaker_index.is_some();
    if log_mode.is_none() && has_speaker && !dialog.continues_message {
        let prefix = format!("{sender} : ");
        if let Some(first) = spans.first_mut() {
            if first.kind == crate::state::ChatSpanKind::Text {
                first.text.insert_str(0, &prefix);
            } else {
                spans.insert(
                    0,
                    crate::state::ChatSpan {
                        text: prefix.clone(),
                        kind: crate::state::ChatSpanKind::Text,
                    },
                );
            }
        }
        text.insert_str(0, &prefix);
    }
    let _ = event_tx.send(AgentEvent::ChatLine {
        line: ChatLine {
            spans,
            channel: event_speech_channel(log_mode, has_speaker),
            sender,
            text,
            server_ts: 0,
            relation: None,
            result: None,
            battle: None,
        },
    });
}

/// The log mode of event dialogue with a speaker. The reference also feeds the
/// whole text to chat as mode 150, which neither of its logs draws, and logs
/// mode 152 once for each log window
/// (docs/event-dialogue-speaker-prefix-paired-survey-131d-w347-20261208.json).
const EVENT_DIALOGUE_LOG_MODE: u8 = 152;

/// The channel event speech logs on. An event string with a chat-log message
/// type logs under it, so the line takes that type's colour and, like every
/// game-table line, prints with no speaker prefix. Speech with a speaker is
/// event dialogue, and speakerless speech with no mode is a Say line.
fn event_speech_channel(log_mode: Option<u8>, has_speaker: bool) -> ChatChannel {
    let log_mode = log_mode.or(has_speaker.then_some(EVENT_DIALOGUE_LOG_MODE));
    match log_mode {
        Some(_) => ChatChannel::GameMessage { log_mode },
        None => ChatChannel::Say,
    }
}

/// Split event speech around every coloured run it carries: an item or key
/// item it names, and each run the event string marked with a colour in
/// [`text_color_span`]. The frame's text is already substituted, so each item
/// name is found again by its wording: the install's log name, else the
/// built-in display name. Item names keep their colour over a highlight.
fn event_speech_spans(
    text: &str,
    nums: &[i32],
    items: &crate::event_dialog::ItemWording,
    colors: &[kuluu_snapshot::ChoiceColorRun],
) -> Vec<crate::state::ChatSpan> {
    use crate::state::ChatSpanKind;
    let mut found = event_speech_item_ranges(text, nums, items);
    for run in colors {
        let kind = match run.code {
            kuluu_snapshot::CHOICE_RUN_OBJECTIVE => Some(ChatSpanKind::Objective),
            code => text_color_span(code),
        };
        let Some(kind) = kind else {
            continue;
        };
        let (start, end) = (run.start as usize, run.end as usize);
        if start >= end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            continue;
        }
        if found
            .iter()
            .any(|&(item_start, item_end, _)| start < item_end && item_start < end)
        {
            continue;
        }
        found.push((start, end, kind));
    }
    speech_spans(text, found)
}

/// Split event speech around every item or key item it names, so the log
/// colours each name as the reference does
/// (docs/event-mines-opening-live-observations.json).
#[cfg(test)]
fn event_speech_item_spans(
    text: &str,
    nums: &[i32],
    items: &crate::event_dialog::ItemWording,
) -> Vec<crate::state::ChatSpan> {
    speech_spans(text, event_speech_item_ranges(text, nums, items))
}

/// Byte ranges of the item and key-item names in event speech.
fn event_speech_item_ranges(
    text: &str,
    nums: &[i32],
    items: &crate::event_dialog::ItemWording,
) -> Vec<(usize, usize, crate::state::ChatSpanKind)> {
    use crate::state::ChatSpanKind;
    let folded = text.to_ascii_lowercase();
    let mut found: Vec<(usize, usize, ChatSpanKind)> = Vec::new();
    // Id 0 names no item. Without this filter, a zero parameter matched the
    // closing full stop of Azette's license line and coloured it as an item.
    let mut candidates: Vec<_> = nums
        .iter()
        .filter_map(|&n| u16::try_from(n).ok())
        .filter(|&id| id != 0)
        .map(|id| {
            let names = [
                (items.item_log_name(id), ChatSpanKind::Item),
                (items.item_log_plural_name(id), ChatSpanKind::Item),
                (
                    ffxi_vocab::item_names::lookup(id).map(str::to_string),
                    ChatSpanKind::Item,
                ),
                // The plural comes first: "Moglophones II" would otherwise match
                // only its singular stem and leave the rest of the name plain.
                (items.key_item_plural_text(id), ChatSpanKind::KeyItem),
                (items.key_item_name(id), ChatSpanKind::KeyItem),
            ];
            let longest = names
                .iter()
                .filter_map(|(name, _)| name.as_ref())
                .filter(|name| folded.contains(&name.to_ascii_lowercase()))
                .map(String::len)
                .max();
            (longest, names)
        })
        .collect();
    // A menu's parameters list "pungent powder" before "pungent powder II".
    // The longest name claims its text first, so the suffix stays in its span.
    candidates.sort_by_key(|(longest, _)| std::cmp::Reverse(*longest));
    for (_, names) in candidates {
        let hit = names.into_iter().find_map(|(name, kind)| {
            // Unused ids carry the name ".", which would colour a full stop.
            let name = name.filter(|n| n.chars().any(char::is_alphanumeric))?;
            let lower = name.to_ascii_lowercase();
            let at = folded.match_indices(&lower).map(|(at, _)| at).find(|&at| {
                !text[..at].ends_with(char::is_alphanumeric)
                    && !found
                        .iter()
                        .any(|&(start, end, _)| at < end && start < at + lower.len())
            })?;
            // A plural suffix belongs to the same word ("voucher" + "s").
            let mut end = at + lower.len();
            while let Some(ch) = text[end..].chars().next() {
                if !ch.is_alphabetic() {
                    break;
                }
                end += ch.len_utf8();
            }
            Some((at, end, kind))
        });
        found.extend(hit);
    }
    found
}

/// Turn sorted, non-overlapping byte ranges into spans that cover `text`.
fn speech_spans(
    text: &str,
    mut found: Vec<(usize, usize, crate::state::ChatSpanKind)>,
) -> Vec<crate::state::ChatSpan> {
    use crate::state::{ChatSpan, ChatSpanKind};
    if found.is_empty() {
        return Vec::new();
    }
    found.sort_by_key(|&(at, _, _)| at);
    let mut spans = Vec::new();
    let mut cursor = 0;
    for (at, end, kind) in found {
        if at > cursor {
            spans.push(ChatSpan {
                text: text[cursor..at].to_string(),
                kind: ChatSpanKind::Text,
            });
        }
        spans.push(ChatSpan {
            text: text[at..end].to_string(),
            kind,
        });
        cursor = end;
    }
    if cursor < text.len() {
        spans.push(ChatSpan {
            text: text[cursor..].to_string(),
            kind: ChatSpanKind::Text,
        });
    }
    spans
}

/// Mode low byte of s2c 0x052 EVENTUCOFF (u32 right after the 4-byte
/// sub-header); CancelEvent packs the cancelled event id in the high bits
/// (vendor/server/src/map/packets/s2c/0x052_eventucoff.cpp GP_SERV_COMMAND_EVENTUCOFF::GP_SERV_COMMAND_EVENTUCOFF).
fn eventucoff_mode_of(data: &[u8]) -> Option<u32> {
    Some(u32::from(eventucoff_control(data)?.case))
}

/// The full s2c 0x052 control word: case and unsigned 24-bit event key.
fn eventucoff_control(data: &[u8]) -> Option<ffxi_event::EventControl> {
    let bytes: [u8; 4] = data.get(0..4)?.try_into().ok()?;
    Some(ffxi_event::EventControl::from_word(u32::from_le_bytes(
        bytes,
    )))
}

/// s2c 0x052 EVENTUCOFF cases that this shared handler owns. Fishing release
/// is a rejected cast (no rod, bait or fishing spot) or the end of fishing.
/// CancelEvent belongs to the event driver: receipt only stores a scoped
/// request, and the driver cancels and submits 0x05B after its actor pass
/// (docs/event-external-provider-observations.json, `packet_control`).
/// EventRecvPending, the ack after every processed 0x05B, must not clear
/// anything: a chained event's 0x032 trigger can precede it.
fn handle_eventucoff(data: &[u8], event_tx: &EventSender) {
    if eventucoff_mode_of(data) == Some(ffxi_proto::map::eventucoff_mode::FISHING) {
        let _ = event_tx.send(AgentEvent::FishingEnded);
    }
}

/// Chat Attr bit 0: the speaker is a game master, whose name the reference tags `[GM]`.
const CHAT_ATTR_GM: u8 = 0x01;
/// Chat Attr bit 3: the text starts with a DAT message reference and five parameters.
const CHAT_ATTR_MESSAGE_REF: u8 = 0x08;
/// The reference shows at most this many text bytes of a chat packet (static survey
/// survey-e1c4-xq, kuluu-next-1yjl.60).
const CHAT_TEXT_CAP: usize = 150;

fn decode_chat_std(
    data: &[u8],
    names: &impl ffxi_proto::autotranslate::NameResolver,
) -> Option<ChatLine> {
    const PREFIX: usize = 4 + 15;
    if data.len() < PREFIX {
        return None;
    }
    let kind = data[0];
    // "NS" chat kinds mean "No speaker object displayed" — retail renders the
    // text with no speaker attribution (used for unattributed NPC narration like
    // the Home Point description). Blank the sender so the HUD omits the prefix
    // (vendor/server/src/map/enums/chat_message_type.h CHAT_MESSAGE_TYPE MESSAGE_NS_SAY).
    // The retail rendering is unverified; the kind is a server contract.
    let attr = data[1];
    let mut sender = if is_no_speaker_chat_kind(kind) {
        String::new()
    } else {
        trim_nul_string(&data[4..PREFIX])
    };
    if let Some(icon) = assist_rank_icon(kind, data[2], data[3]) {
        sender.insert(0, icon.marker());
    }
    if attr & CHAT_ATTR_GM != 0 {
        // The tag also keeps the speaker out of the blacklist match, as the reference does.
        sender.insert_str(0, "[GM]");
    }
    let body = &data[PREFIX..];
    // The reference printed nothing for a well-formed message reference (f1 1..10, four ids)
    // and died on a short one (kuluu-next-axig), so Kuluu drops every such line.
    if attr & CHAT_ATTR_MESSAGE_REF != 0 {
        return None;
    }
    let body = &body[..body.len().min(CHAT_TEXT_CAP)];
    let mut text = decode_chat_text(body, names);
    let channel = match chat_log_mode(kind) {
        Some(log_mode) => {
            // The server ends these lines with a newline; the log shows none.
            text.truncate(text.trim_end_matches('\n').len());
            ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            }
        }
        None => ChatChannel::from_chat_kind(kind),
    };
    Some(ChatLine {
        spans: Vec::new(),
        channel,
        sender,
        text,
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    })
}

/// The rank icon of a received Assist line. Its s2c 0x017 data word holds the
/// mastery rank in the low byte and the mentor rank in the high byte; a zero
/// word carries no icon.
fn assist_rank_icon(
    kind: u8,
    mastery_rank: u8,
    mentor_rank: u8,
) -> Option<ffxi_proto::assist_channel::RankIcon> {
    use ffxi_proto::map::chat_kind as k;
    (matches!(kind, k::ASSIST_J | k::ASSIST_E) && (mastery_rank, mentor_rank) != (0, 0))
        .then(|| ffxi_proto::assist_channel::RankIcon::new(mentor_rank, mastery_rank))
}

/// The header the reference logs on its own line before each system-1 and
/// system-2 chat line.
const SYSTEM_MESSAGE_HEADER: &str = "----== SystemMessage ==----";

/// The chat-log mode the reference gives a server system chat kind. It
/// colours kinds 6 and 7, both printed under [`SYSTEM_MESSAGE_HEADER`], as mode
/// 200 and kind 29 as mode 121 with no header (GM `printToPlayer` trials on
/// the November reference).
fn chat_log_mode(kind: u8) -> Option<u8> {
    use ffxi_proto::map::chat_kind as k;
    match kind {
        k::SYSTEM_1 | k::SYSTEM_2 => Some(200),
        k::SYSTEM_3 => Some(121),
        _ => None,
    }
}

fn has_system_header(kind: u8) -> bool {
    use ffxi_proto::map::chat_kind as k;
    matches!(kind, k::SYSTEM_1 | k::SYSTEM_2)
}

/// The `MESSAGE_NS_*` "No speaker object displayed" chat kinds
/// (chat_message_type.h): same channel/color as their base kind but with no
/// speaker attribution.
fn is_no_speaker_chat_kind(kind: u8) -> bool {
    use ffxi_proto::map::chat_kind as k;
    matches!(
        kind,
        k::NS_SAY | k::NS_SHOUT | k::NS_PARTY | k::NS_LINKSHELL | k::NS_LINKSHELL2
    )
}

// A GM prompt is a CHAT_STD of kind MESSAGE_GMPROMPT from any sender. The
// server's customMenu uses it with the sender `_CUSTOM_MENU` and reads the
// reply tell back (vendor/server/src/map/lua/luautils.cpp HandleCustomMenu).
const MESSAGE_GMPROMPT: u8 = 12; // vendor/server/src/map/enums/chat_message_type.h
/// The sender of a customMenu prompt
/// (vendor/server/src/map/lua/lua_baseentity.cpp customMenu).
const CUSTOM_MENU_SENDER: &str = "_CUSTOM_MENU";
/// The choices the reference keeps from a prompt
/// (docs/speaker-gmtell-trigger-research-20261201.md).
const GM_PROMPT_MAX_CHOICES: usize = 8;
/// HandleCustomMenu extracts the result after this marker and drops the
/// trailing `)`; "Canceled." takes its onCancelled branch.
const GM_TELL_RESULT_MARKER: &str = ": Result (";
const GM_TELL_CANCEL: &str = "Canceled.";
/// The reference's answer to a prompt that finds every slot taken
/// (docs/speaker-gmtell-trigger-research-20261201.md, paired observation).
const GM_TELL_SLOTS_FULL: &str =
    "Currently four GMTELL's have been received. This GMTELL was invalidated.";

/// The answer of [`AgentCommand::PlayerSearchEmptyList`]: no rows, without a query.
fn empty_player_search(revision: u64, scope: kuluu_snapshot::PlayerSearchScope) -> [AgentEvent; 2] {
    [
        AgentEvent::PlayerSearchRequested { revision, scope },
        AgentEvent::PlayerSearchResults {
            revision,
            scope,
            total: 0,
            players: Vec::new(),
        },
    ]
}

/// The current form of [`AgentCommand::CustomMenuRespond`].
fn custom_menu_answer(title: String, option: Option<String>) -> AgentCommand {
    use kuluu_snapshot::GmTellOutcome;
    AgentCommand::GmTellAnswer {
        sender: CUSTOM_MENU_SENDER.to_owned(),
        title,
        outcome: option.map_or(GmTellOutcome::Canceled, GmTellOutcome::Picked),
    }
}

/// A CHAT_STD body's GM prompt: `None` for another chat kind, `Some(None)` for
/// a prompt that the reference closes unseen because it has no choice.
fn decode_gm_prompt(
    data: &[u8],
    names: &impl ffxi_proto::autotranslate::NameResolver,
) -> Option<Option<kuluu_snapshot::GmTellPrompt>> {
    const PREFIX: usize = 4 + 15;
    if data.len() < PREFIX || data[0] != MESSAGE_GMPROMPT {
        return None;
    }
    let text = ffxi_proto::autotranslate::readable(&decode_chat_text(&data[PREFIX..], names));
    let mut tokens = gm_prompt_tokens(&text).into_iter();
    let title = tokens.next().unwrap_or_default();
    let choices: Vec<String> = tokens.take(GM_PROMPT_MAX_CHOICES).collect();
    Some(
        (!title.is_empty() && !choices.is_empty()).then(|| kuluu_snapshot::GmTellPrompt {
            sender: trim_nul_string(&data[4..PREFIX]),
            title,
            choices,
        }),
    )
}

/// Splits at spaces and tabs. A token that starts with `"` runs to the next `"`.
fn gm_prompt_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        if rest.is_empty() {
            return tokens;
        }
        let (token, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_at(rest.find([' ', '\t']).unwrap_or(rest.len())),
        };
        tokens.push(token.to_string());
        rest = after;
    }
}

/// The reply tell's text. The result must be the final token so that the
/// server's trailing-`)` strip recovers it exactly.
fn gm_tell_reply(player: &str, title: &str, outcome: &kuluu_snapshot::GmTellOutcome) -> String {
    use kuluu_snapshot::GmTellOutcome;
    let result = match outcome {
        GmTellOutcome::Picked(choice) => choice,
        GmTellOutcome::Canceled => GM_TELL_CANCEL,
        GmTellOutcome::SlotsFull => return GM_TELL_SLOTS_FULL.to_string(),
    };
    format!("GMTELL({player}): Question({title}){GM_TELL_RESULT_MARKER}{result})")
}

/// The reference's refusal of `/logout` while an event frame is up. It was
/// observed for a text event and for the chocobo naming word list
/// (docs/events-quests-paired-observations-20261201.json,
/// docs/chocobo-naming-escape-logout-observations-20261205-w17.json). The
/// event stays open and no logout starts.
const LOGOUT_REFUSED_IN_EVENT: &str = "You cannot use that command at this time.";

/// Whether chat text is a `/logout` that would start a logout: no argument or
/// `on`. Text sent through the agent chat command reaches the session without
/// the slash parser, which refuses the same typed line. The refusal of
/// `/shutdown` was not observed, so it is not matched here.
fn is_logout_start(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let is_command = words
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("/logout"));
    let argument_starts = words
        .next()
        .is_none_or(|arg| arg.eq_ignore_ascii_case("on"));
    is_command && argument_starts && words.next().is_none()
}

/// Tells the player when outgoing text exceeds the wire budget; only whole characters are sent.
fn report_chat_truncation(text: &str, event_tx: &EventSender) {
    let (_, sent) = ffxi_proto::text::encode_within(text, CHAT_TEXT_MAX_BYTES);
    if sent < text.chars().count() {
        let _ = event_tx.send(AgentEvent::Error {
            message: format!(
                "message truncated to {sent} of {} characters ({CHAT_TEXT_MAX_BYTES}-byte limit)",
                text.chars().count()
            ),
        });
    }
}

/// Chat-log text. Its phrases keep their `ffxi_proto::autotranslate` markers.
fn decode_chat_text(bytes: &[u8], names: &impl ffxi_proto::autotranslate::NameResolver) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    ffxi_proto::autotranslate::decode_marked(&bytes[..end], names)
}

fn trim_nul_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// GP_CLI_COMMAND_AUC::validate ranges Commission/BidPrice/LimitPrice
/// 1..=AUCTION_PRICE_MAX (vendor/server/src/map/packets/c2s/0x04e_auc.cpp).
fn auc_price_valid(price: u32, event_tx: &EventSender) -> bool {
    let valid = (1..=ffxi_proto::decode::AUCTION_PRICE_MAX).contains(&price);
    if !valid {
        let _ = event_tx.send(AgentEvent::Error {
            message: format!(
                "auction price {price} outside 1..={}",
                ffxi_proto::decode::AUCTION_PRICE_MAX
            ),
        });
    }
    valid
}

#[derive(Debug)]
enum AhSearchQuery {
    Browse { category: u8, sorts: Vec<u32> },
    History { item_id: u16, stack: bool },
}

/// Runs one AH search-server round-trip off the session loop so the 200ms
/// reactor tick never blocks on TCP. `inflight` serializes searches; the task
/// clears it before publishing so the result event is the reopen signal.
fn spawn_ah_search(
    inflight: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    event_tx: &EventSender,
    endpoint: crate::search_client::SearchEndpoint,
    query: AhSearchQuery,
) {
    use std::sync::atomic::Ordering;
    if inflight.swap(true, Ordering::AcqRel) {
        let _ = event_tx.send(AgentEvent::Error {
            message: "auction search already in flight".into(),
        });
        return;
    }
    let _ = event_tx.send(AgentEvent::AuctionOpStarted {
        op: crate::state::AuctionBusy::Downloading,
    });
    if matches!(query, AhSearchQuery::History { .. }) {
        let _ = event_tx.send(AgentEvent::AuctionHistoryPending);
    }
    let inflight = inflight.clone();
    let event_tx = event_tx.clone();
    tokio::spawn(async move {
        let event = match query {
            AhSearchQuery::Browse { category, sorts } => {
                match crate::search_client::ah_list(&endpoint, category, &sorts).await {
                    Ok(catalog) => AgentEvent::AuctionBrowseResults {
                        category,
                        total: catalog.total,
                        listings: catalog.listings.into_iter().map(Into::into).collect(),
                    },
                    Err(e) => {
                        tracing::warn!(error = %format!("{e:#}"), "AH browse failed");
                        AgentEvent::AuctionSearchFailed
                    }
                }
            }
            AhSearchQuery::History { item_id, stack } => history_event(
                crate::search_client::ah_history(&endpoint, item_id, stack).await,
                stack,
            ),
        };
        inflight.store(false, Ordering::Release);
        let _ = event_tx.send(event);
    });
}

/// Runs one party-list search-server round trip off the session loop and
/// publishes its rows or its failure.
fn spawn_party_list(
    event_tx: &EventSender,
    endpoint: crate::search_client::SearchEndpoint,
    group_id: u32,
) {
    let event_tx = event_tx.clone();
    tokio::spawn(async move {
        let event = match crate::search_client::party_list(&endpoint, group_id).await {
            Ok(members) => {
                tracing::info!(group_id, members = members.len(), "party list answered");
                AgentEvent::PartyMemberListResults { group_id, members }
            }
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), group_id, "party list unavailable");
                AgentEvent::PartyMemberListUnavailable { group_id }
            }
        };
        let _ = event_tx.send(event);
    });
}

/// Runs one Link List search-server round trip off the session loop and
/// publishes its rows or its failure under the caller's request id.
fn spawn_linkshell_roster(
    event_tx: &EventSender,
    endpoint: crate::search_client::SearchEndpoint,
    shell_id: u32,
    request: u64,
) {
    let event_tx = event_tx.clone();
    tokio::spawn(async move {
        let event = match crate::search_client::linkshell_roster(&endpoint, shell_id).await {
            Ok(members) => {
                tracing::info!(
                    shell_id,
                    members = members.len(),
                    "linkshell roster answered"
                );
                AgentEvent::LinkshellRosterResults {
                    shell_id,
                    request,
                    members,
                }
            }
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), shell_id, "linkshell roster unavailable");
                AgentEvent::LinkshellRosterUnavailable { shell_id, request }
            }
        };
        let _ = event_tx.send(event);
    });
}

/// Map a history lookup outcome to its event. The error chain goes to tracing
/// only; the player sees an unavailable history, never the internal text.
fn history_event(result: anyhow::Result<ffxi_proto::search::AhHistory>, stack: bool) -> AgentEvent {
    match result {
        Ok(h) => AgentEvent::AuctionHistoryResults {
            history: crate::state::AhHistoryView::from_wire(h, stack),
        },
        Err(e) => {
            tracing::warn!(error = %format!("{e:#}"), "AH history unavailable");
            AgentEvent::AuctionHistoryUnavailable
        }
    }
}

/// Returns whether the datagram left; a failure is reported.
async fn send_pbx(
    map: &mut MapClient,
    op: &crate::state::DeliveryBoxOp,
    sub_seq: &mut u16,
    server_last_seq: u16,
    event_tx: &EventSender,
) -> bool {
    let payload = build_subpacket_pbx(*sub_seq, op);
    tracing::info!(?op, "sending 0x04D PBX");
    *sub_seq = sub_seq.wrapping_add(1);
    if let Err(e) = map
        .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
        .await
    {
        tracing::warn!(error = %e, "pbx send failed");
        let _ = event_tx.send(AgentEvent::Error {
            message: format!("delivery box send: {e}"),
        });
        return false;
    }
    true
}

/// Adds the delivery box's next queued datagram to the periodic send once it is
/// due: one request datagram per send, as the pinned reference paces them
/// (docs/delivery-search-paired-observations-survey-b64a-w40-20261227.json).
fn write_delivery_datagram(
    dbox: &mut crate::delivery_box::DeliveryBoxSession,
    cadence: &send_cadence::SendCadence,
    now: std::time::Instant,
    sub_seq: &mut u16,
    payload: &mut Vec<u8>,
) {
    if !cadence.due(now) {
        return;
    }
    let Some(ops) = dbox.next_datagram() else {
        return;
    };
    for op in &ops {
        tracing::info!(?op, "sending 0x04D PBX");
        payload.extend(build_subpacket_pbx(*sub_seq, op));
        *sub_seq = sub_seq.wrapping_add(1);
    }
}

/// Send the lookup's in-flight Query. A failed send ends the lookup at the
/// next tick.
async fn send_recipient_query(
    map: &mut MapClient,
    lookup: &mut crate::delivery_box::RecipientLookup,
    name: String,
    sub_seq: &mut u16,
    server_last_seq: u16,
    event_tx: &EventSender,
) {
    let op = crate::state::DeliveryBoxOp::Query { recipient: name };
    if !send_pbx(map, &op, sub_seq, server_last_seq, event_tx).await {
        lookup.send_failed(std::time::Instant::now());
    }
}

// LSB kicks a character whose ITEM_STACK requests for one container arrive faster
// than 1/sec (vendor/server/src/map/packets/c2s/0x03a_item_stack.cpp GP_CLI_COMMAND_ITEM_STACK::process); 1.1s
// keeps a margin over that window.
const ITEM_STACK_MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1100);

/// Whether an ITEM_STACK for `container` may be sent now. Records `now` as the
/// last-sent time when it returns true, so the throttle is per-container.
fn item_stack_allowed(
    last: &mut std::collections::HashMap<u8, std::time::Instant>,
    container: u8,
    now: std::time::Instant,
) -> bool {
    let too_soon = last
        .get(&container)
        .is_some_and(|t| now.duration_since(*t) < ITEM_STACK_MIN_INTERVAL);
    if !too_soon {
        last.insert(container, now);
    }
    !too_soon
}

/// Retail prints nothing when you step in or out of a Mog House, so both lines
/// go to the dev-HUD-only debug channel.
/// That retail prints nothing is unverified.
fn note_mog_transition(now_in_mog: bool, was: &mut bool, event_tx: &EventSender) {
    let text = if now_in_mog && !*was {
        "Entered a Mog House: the zone id stays the surrounding city's and the \
         entity stream is filtered server-side. /mhexit leaves."
    } else if !now_in_mog && *was {
        "Left the Mog House."
    } else {
        *was = now_in_mog;
        return;
    };
    let _ = event_tx.send(AgentEvent::ChatLine {
        line: crate::state::ChatLine {
            spans: Vec::new(),
            channel: crate::state::ChatChannel::Debug,
            sender: "<client>".into(),
            text: text.into(),
            server_ts: 0,
            relation: None,
            result: None,
            battle: None,
        },
    });
    *was = now_in_mog;
}

fn party_member_from_attrs(
    attrs: &decode::PartyAttrs,
    extra: Option<&decode::PartyListExtra>,
) -> crate::state::PartyMember {
    crate::state::PartyMember {
        id: attrs.unique_no,
        act_index: attrs.act_index,
        name: extra.and_then(|e| e.name.clone()),
        hp: attrs.hp,
        mp: attrs.mp,
        tp: attrs.tp,
        hp_pct: attrs.hpp,
        mp_pct: attrs.mpp,
        zone_no: attrs.zone_no,
        main_job: attrs.mjob_no,
        main_job_lv: attrs.mjob_lv,
        sub_job: attrs.sjob_no,
        sub_job_lv: attrs.sjob_lv,
        is_party_leader: extra.map(|e| e.is_party_leader).unwrap_or(false),
        is_alliance_leader: extra.map(|e| e.is_alliance_leader).unwrap_or(false),
        // GROUP_ATTR carries no GAttr; NO_PARTY keeps an attrs-only update from
        // claiming party 0 until the next GROUP_LIST refreshes it.
        party_no: extra.map(|e| e.party_no).unwrap_or(decode::NO_PARTY),
        is_level_sync: extra.is_some_and(|e| e.is_level_sync),
        in_mog_house: attrs.moghouse_flg != 0,
    }
}

async fn send_myroom_job(
    map: &mut MapClient,
    main_job: Option<u8>,
    sub_job: Option<u8>,
    sub_seq: &mut u16,
    server_last_seq: u16,
    event_tx: &EventSender,
) {
    let payload = build_subpacket_myroom_job(*sub_seq, main_job, sub_job);
    tracing::info!(?main_job, ?sub_job, "sending 0x100 MYROOM_JOB");
    *sub_seq = sub_seq.wrapping_add(1);
    if let Err(e) = map
        .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
        .await
    {
        tracing::warn!(error = %e, "myroom_job send failed");
        let _ = event_tx.send(AgentEvent::Error {
            message: format!("ChangeJob send: {e}"),
        });
    }
}

// The face target after a cursor change in `selection_zone`: the cursor's own index, also on
// the player. The server resolves its cursor target from it (vendor/server/src/map/lua/
// lua_base_entity.cpp getCursorTarget). The reference sends its own index after a self Cure
// (docs/remote-caster-mw00-control-implement-084c-w332-20261224.json). A change from another
// zone is stale.
fn face_target_after_selection(
    current: u16,
    selection_zone: u16,
    current_zone: u16,
    target_index: u16,
) -> u16 {
    if selection_zone == current_zone {
        target_index
    } else {
        current
    }
}

// The face target after an action. A self cast with nothing else selected faces the caster
// (docs/remote-caster-mw00-control-implement-084c-w332-20261224.json). A self cast with
// another target selected was not recorded, so that target stays.
fn face_target_after_action(
    current: u16,
    kind: &crate::state::ActionKind,
    target_index: u16,
    self_act_index: Option<u16>,
) -> u16 {
    let self_cast = matches!(kind, crate::state::ActionKind::CastMagic { .. })
        && self_act_index == Some(target_index);
    if self_cast && current == 0 {
        target_index
    } else {
        current
    }
}

// Standing means the position of the previous position update is unchanged.
fn move_flame(last_sent: Option<Vec3>, now: Vec3) -> u16 {
    if last_sent == Some(now) {
        ffxi_proto::map::c2s::pos::MOVE_FLAME_STANDING
    } else {
        0
    }
}

pub const SESSION_TICK_PERIOD: std::time::Duration = std::time::Duration::from_millis(100);

/// Period of the event VM clock. A timed wait ends on a tick: at the session
/// period each 0.5 s narration wait took 0.7 s. The original frame loop sleeps
/// whole milliseconds until 0.06 x ms reaches the 2-unit divisor, so a frame is
/// 34 ms, not 33.33 ms.
pub(crate) const EVENT_TICK_PERIOD: std::time::Duration = std::time::Duration::from_millis(34);

/// Step between participant requests until the session sets the send
/// interval. The reference sends one request per periodic datagram, 12 event
/// frames apart (docs/event-gate-request-pacing-survey-131d-w481-20261208.json).
const EVENT_ACTOR_STEP_PERIOD: std::time::Duration = send_cadence::SEND_BASE_INTERVAL;

/// Event frames between the last participant's arrival and the start. The
/// arrival frame builds the model and the next one runs the init update; the
/// existing readiness handoff dispatches on the frame after.
const EVENT_LAST_ARRIVAL_TICKS: u32 = 2;

/// Cost of one present participant the walk passes between two requests.
/// Mog Garden event 2047 has 51 present participants between the player and
/// index 9. The reference took 25 and 36 event frames for that pass
/// (docs/event-gate-request-pacing-retrial-survey-131d-w487-20261208.json,
/// docs/event-gate-request-pacing-survey-131d-w481-20261208.json), about 0.6
/// frame each. Three-participant passes there cost 0 and 12 frames, so the
/// cost is not uniform; this fits the one long pass.
const EVENT_PRESENT_PASS_COST: std::time::Duration =
    std::time::Duration::from_micros(34_000 * 3 / 5);

/// Update flags an entity must have received since it appeared to count as
/// loaded: position, status and general (HP) data. The reference's exact
/// complete-spawn mask is unread.
const SPAWN_COMPLETE_BITS: u8 = 0x07;

/// Whether the actor at `index` is in the entity table with a complete initial
/// update. Despawned entities are removed from the table.
fn entity_present(
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    index: u16,
) -> bool {
    kind_cache.values().any(|cached| {
        cached.act_index == index && cached.spawn_bits & SPAWN_COMPLETE_BITS == SPAWN_COMPLETE_BITS
    })
}

/// Whether the actor at `index` spawned `CUTSCENE_ONLY` and kept that status.
/// The reference builds no model for it until an event's start pass reaches it.
fn entity_cutscene_only(
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    index: u16,
) -> bool {
    kind_cache
        .values()
        .any(|cached| cached.act_index == index && cached.cutscene_only)
}

/// What a participant load does this tick.
#[derive(Debug, PartialEq, Eq)]
enum EventLoadStep {
    /// Send a request for the entity at this index.
    Request(u16),
    /// The current step has not ended.
    Waiting,
    /// Every participant is present; the event runs.
    Ready,
    /// The load outlived its zone.
    Dropped,
}

/// An event held until every participant the event DAT names is present
/// (docs/event-participant-load-gate-static-research-20261207.json). The
/// walk follows DAT order and sends at most one request per step, for the
/// first absent participant, whether or not the previous one was answered.
/// The hold has no timeout.
struct EventActorLoad {
    trigger: EventTrigger,
    /// `None` is the local player.
    participants: Vec<Option<u16>>,
    /// When the next request may go out.
    next_at: std::time::Instant,
    /// DAT position after the last requested participant. The walk resumes
    /// there, and each present participant it passes delays the next request.
    cursor: usize,
    /// When the start pass ends: set at the trigger when every participant
    /// was present, else when the last one arrives. The load is not ready
    /// before then.
    start_at: Option<std::time::Instant>,
    /// Spacing of requests: the interval of the periodic datagram, which
    /// each request takes the place of.
    period: std::time::Duration,
    /// A 0x52 case 2 key admitted while the event was active but not yet
    /// bootstrapped. The event's first post-actor check decides it.
    server_cancel: Option<u32>,
    /// The zone the 0x00A zone-in event arrived in, for the zone-in load. It also waits
    /// for the viewer's arrival report.
    zone_in: Option<u16>,
    /// The own-actor admission was reported to the render side.
    own_admitted: bool,
}

impl EventActorLoad {
    fn new(trigger: EventTrigger, participants: Vec<Option<u16>>, now: std::time::Instant) -> Self {
        Self {
            trigger,
            participants,
            // The caller moves this to the next periodic send.
            next_at: now + EVENT_ACTOR_STEP_PERIOD,
            cursor: 0,
            start_at: None,
            period: EVENT_ACTOR_STEP_PERIOD,
            server_cancel: None,
            zone_in: None,
            own_admitted: false,
        }
    }

    /// True once, on the first step the own actor is present or the load is ready. The
    /// reference sets the own-actor participant flag in the frame the own 0x00D arrives
    /// during admission, and the nameplate under Invisible follows it.
    fn take_own_admission(&mut self, own_present: bool, ready: bool) -> bool {
        if self.own_admitted || !(own_present || ready) {
            return false;
        }
        self.own_admitted = true;
        true
    }

    /// Incoming 0x52 case 2 during the load: admit only the loading event's key.
    /// A rejected request keeps any earlier admitted one.
    fn receive_server_cancel(&mut self, incoming_key: u32) -> bool {
        if incoming_key != u32::from(self.trigger.event_id) {
            return false;
        }
        self.server_cancel = Some(incoming_key);
        true
    }

    /// Sets when the first request may go out: the next periodic send.
    fn set_first_request_at(&mut self, at: std::time::Instant) {
        self.next_at = at;
    }

    fn set_step_period(&mut self, period: std::time::Duration) {
        self.period = period;
    }

    /// Holds the start for the pass the reference runs even when every
    /// participant is loaded. Its walk begins on the second frame after
    /// s2c 0x032 and flags each participant that has a model at once. A
    /// participant without one, `unbuilt` of them, builds its model that
    /// frame and is flagged on the next. The VM starts on the frame the walk
    /// ends: frame 4 for `!cs 205` (two unbuilt) and frame 6 for zone 230
    /// event 821 (four unbuilt of nine)
    /// (docs/event-start-pass-model-wait-20261215.json).
    fn schedule_start_pass(&mut self, now: std::time::Instant, unbuilt: usize) {
        self.start_at = Some(now + EVENT_TICK_PERIOD * (2 + unbuilt as u32));
    }

    /// Counts the participants the reference has no model for at the trigger.
    fn unbuilt_participants(&self, own: u16, unbuilt: impl Fn(u16) -> bool) -> usize {
        self.participants
            .iter()
            .filter(|participant| unbuilt(participant.unwrap_or(own)))
            .count()
    }

    /// Whether the walk still has an absent participant to request in
    /// `zone`. Those requests take the place of the periodic datagram. The
    /// start pass, an unknown own index and the zone-in arrival hold send no
    /// request, so the periodic datagram continues through them.
    fn requests_replace_periodic_datagram(
        &self,
        zone: u16,
        own: Option<u16>,
        present: impl Fn(u16) -> bool,
    ) -> bool {
        let Some(own) = own else {
            return false;
        };
        self.zone_in.unwrap_or(self.trigger.event_zone) == zone && !self.all_present(own, present)
    }

    fn all_present(&self, own: u16, present: impl Fn(u16) -> bool) -> bool {
        self.participants
            .iter()
            .all(|participant| present(participant.unwrap_or(own)))
    }

    /// Advances the walk. A request goes out when its step has begun, and an
    /// absent participant is requested again at the next step. The step
    /// deadline advances from the previous deadline, so the coarse session
    /// tick does not stretch the median spacing.
    fn step(
        &mut self,
        now: std::time::Instant,
        own: u16,
        present: impl Fn(u16) -> bool,
    ) -> EventLoadStep {
        let Some(position) = self
            .participants
            .iter()
            .position(|participant| !present(participant.unwrap_or(own)))
        else {
            let start_at = *self
                .start_at
                .get_or_insert(now + EVENT_TICK_PERIOD * EVENT_LAST_ARRIVAL_TICKS);
            return if now < start_at {
                EventLoadStep::Waiting
            } else {
                EventLoadStep::Ready
            };
        };
        let index = self.participants[position].unwrap_or(own);
        // The walk passes the present participants after the last request
        // and before this one, so their cost delays this request.
        let passed = self
            .participants
            .get(self.cursor..position)
            .map_or(0, |between| {
                between
                    .iter()
                    .filter(|participant| present(participant.unwrap_or(own)))
                    .count()
            });
        let ready_at = self.next_at + EVENT_PRESENT_PASS_COST * passed as u32;
        if now < ready_at {
            return EventLoadStep::Waiting;
        }
        self.cursor = position + 1;
        let due = ready_at + self.period;
        self.next_at = if due > now { due } else { now + self.period };
        EventLoadStep::Request(index)
    }
}

/// How long after a zone-in that out-of-order / duplicate self-position carriers
/// from around the transition are still expected to arrive (the double-bootstrap
/// re-floods, and pre-transition echoes can land late). Within this window a carrier
/// whose position is far (> snap threshold) from where we actually stand is treated as
/// stale — an old-zone coordinate or re-sent snapshot — and must not yank us across
/// zones (see reconcile_self_pos `refuse_snap`). A legitimate server teleport does
/// not happen in the first moments of a zone, so refusing Snap here cannot mask a
/// real correction.
const ZONE_IN_SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq)]
enum SelfPosReconcile {
    KeepLocal,

    Rubberband { target: Vec3 },

    Snap,
}

fn reconcile_self_pos(local: Vec3, server: Vec3, refuse_snap: bool) -> SelfPosReconcile {
    let dx = server.x - local.x;
    let dy = server.y - local.y;
    let dz = server.z - local.z;
    let dist_sq = dx * dx + dy * dy + dz * dz;

    if dist_sq <= 2.0 * 2.0 {
        SelfPosReconcile::KeepLocal
    } else if dist_sq <= 10.0 * 10.0 {
        SelfPosReconcile::Rubberband { target: server }
    } else if refuse_snap {
        SelfPosReconcile::KeepLocal
    } else {
        SelfPosReconcile::Snap
    }
}

fn lerp_toward(cur: Vec3, target: Vec3, max_step: f32) -> (Vec3, bool) {
    let dx = target.x - cur.x;
    let dy = target.y - cur.y;
    let dz = target.z - cur.z;
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist <= max_step || dist <= 1e-4 {
        return (target, true);
    }
    let f = max_step / dist;
    (
        Vec3 {
            x: cur.x + dx * f,
            y: cur.y + dy * f,
            z: cur.z + dz * f,
        },
        false,
    )
}

/// Client mirror of `PChar->isInEvent()`
/// (vendor/server/src/map/entities/char_entity.cpp CCharEntity::isInEvent):
/// an event the VM still drives, or one whose 0x05B EVENT_END has not gone out.
pub(super) fn in_event(
    dialog: &crate::event_dialog::DialogSession,
    pending_event_end: &[(u32, u16, u16)],
) -> bool {
    dialog.active_end().is_some() || !pending_event_end.is_empty()
}

/// The shown form of a zone-table name: underscores become spaces. A name the
/// server sends is shown verbatim and does not go through here
/// (docs/pet-and-wide-scan-name-observation-20261226.json).
fn entity_display_name(raw: &str) -> String {
    raw.replace('_', " ")
}

/// Release a pinned event when the player walks away from it. Only the
/// developer release does this; other policies never release on drift.
fn should_release_on_walkaway(
    dev_release: bool,
    event_controls_position: bool,
    walk_dist: Option<f32>,
) -> bool {
    dev_release && !event_controls_position && walk_dist.is_some_and(|d| d > EVENT_WALKAWAY_YALMS)
}

/// Keepalive-tick state the pending-EVENT_END release reads. Named fields, not
/// positional `bool`s: a swapped pair here silently inverts the release policy.
struct EventEndFlushInputs {
    user_driven: bool,
    watchdog_fires: bool,
    walked_away: bool,
    /// A VM pending tag is in flight: its event must stay open server-side for
    /// OnEventUpdate, so no Mode-0 END may drain it this tick. The session's
    /// liveness check cancels a tag whose ack never arrives with an error in
    /// chat, so the deferral cannot hold the pin indefinitely
    /// (vendor/server/src/map/packets/c2s/0x05b_eventend.cpp).
    tag_in_flight: bool,
}

/// What the tick owes the rest of the loop once the pinned events are drained.
struct EventEndFlush {
    payload: Vec<u8>,
    next_sub_seq: u16,
    released: usize,
    clear_dialog: bool,
}

/// Drain the events still owed a 0x05B and build their subpackets, or `None`
/// when this tick must leave them pinned.
///
/// Retail never times a dialog out (unverified), so the grace timer exists only to unpin an
/// event with nothing on screen; with a frame the player is still reading, the
/// escape hatches are walking away and /endevent. The timer and the walk-away
/// release belong to [`EventEndPolicy::PlayerDrivenWithDevRelease`] only.
///
/// The drained 0x05B ends the event server-side, so only the walk-away path —
/// where the player abandoned the frame — clears the VM session that owns it.
/// A live VM retains the server event until its script finishes, including in
/// headless sessions; EVENTENDXZY validation requires that event to remain active.
fn flush_pending_event_end(
    inputs: EventEndFlushInputs,
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    active_dialog: Option<(u32, u16, u16)>,
    event_zone: u16,
    sub_seq: u16,
) -> Option<EventEndFlush> {
    let dialog_open = active_dialog.is_some();
    // A pending tag in flight owns the server-side event until its s2c ack: a
    // Mode-0 END here would kill it mid-transaction and OnEventUpdate would
    // find no currentEvent (vendor/server/src/map/packets/c2s/0x05b_eventend.cpp).
    let flush = !inputs.tag_in_flight
        && (inputs.walked_away || ((!inputs.user_driven || inputs.watchdog_fires) && !dialog_open));
    if !flush || pending_event_end.is_empty() {
        return None;
    }
    let mut out = EventEndFlush {
        payload: Vec::new(),
        next_sub_seq: sub_seq,
        released: 0,
        clear_dialog: false,
    };
    for pinned in pending_event_end.drain(..) {
        let (unique_no, act_index, event_id) = pinned;
        out.payload.extend(build_subpacket_event_end(
            out.next_sub_seq,
            unique_no,
            act_index,
            event_zone,
            event_id,
            0,
            ffxi_proto::map::c2s::event_end_mode::END,
        ));
        out.next_sub_seq = out.next_sub_seq.wrapping_add(1);
        out.released += 1;
        out.clear_dialog |= inputs.walked_away && active_dialog == Some(pinned);
    }
    Some(out)
}

/// `pending_event_end` is the set of events the server still owes us a 0x05B
/// for, so taking the entry is the authorization to send one. A VM session that
/// outlived the keepalive auto-release must end locally without resending: LSB
/// drops an EVENT_END whose EventPara no longer matches `currentEvent`
/// (vendor/server/src/map/packets/c2s/validation.cpp PacketValidator::isInEvent).
fn take_pending_event_end(
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    unique_no: u32,
    event_id: u16,
) -> bool {
    let before = pending_event_end.len();
    pending_event_end.retain(|(uid, _, en)| !(*uid == unique_no && *en == event_id));
    before != pending_event_end.len()
}

/// LSB force-places the player at exactly (0,0,0) rot 192 on Mog House zone-in
/// (vendor/server/scripts/globals/moghouse.lua moghouseZoneLines), so a MYROOM login's origin
/// seed is authoritative and the near-origin "repair" must not fire.
fn spawn_seed_pos(seed: Vec3, fallback: Option<Vec3>, in_myroom: bool) -> Vec3 {
    if in_myroom {
        return seed;
    }
    apply_zoneline_spawn_fallback(seed, fallback)
}

// XIM synthesizes the MH exit-door actor at native (0, -1, -8) plus a per-model
// doorOffset (research/xim/src/jsMain/kotlin/xim/poc/game/configuration/
// assetviewer/AssetViewer.kt createMogHouseActors, model ids per xim/poc/tools/ZoneChanger.kt:
// 18-36); wire entity order swaps the vertical into `z` (GP_SERV_POS_HEAD x/z/y
// "Not a typo", vendor/server/src/map/packets/s2c/0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN).
fn mh_door_pos(model: u16) -> Vec3 {
    const MH_2F_MODELS: std::ops::RangeInclusive<u16> = 615..=618;
    const SANDORIA_S: u16 = 745;
    const WINDURST_S: u16 = 219;
    const ADOULIN: u16 = 292;
    const BASTOK_S: u16 = 199;
    let (off_x, off_ground) = match model {
        m if MH_2F_MODELS.contains(&m) => (0.0, -3.15),
        SANDORIA_S => (-0.5, 0.0),
        WINDURST_S | ADOULIN => (-1.0, 0.0),
        BASTOK_S => (-1.15, 0.0),
        _ => (0.0, 0.0),
    };
    Vec3 {
        x: off_x,
        y: -8.0 + off_ground,
        z: -1.0,
    }
}

fn mh_door_entity(model: u16) -> Entity {
    Entity {
        id: crate::local_menu::MH_DOOR_ENTITY_ID,
        act_index: 0,
        kind: EntityKind::Npc,
        name: Some(crate::local_menu::MH_DOOR_NAME.to_string()),
        pos: mh_door_pos(model),
        heading: 0,
        hp_pct: None,
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        name_vis: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: Some(ffxi_proto::decode::LookData::Door {
            size: 0,
            door_id: None,
        }),
        npc_state: None,
        char_flags: None,
        status: 0,
        mount_id: None,
        monstrosity: None,
        costume: None,
        job_master_display: None,
        ballista_info: None,
    }
}

fn apply_zoneline_spawn_fallback(seed: Vec3, fallback: Option<Vec3>) -> Vec3 {
    const ORIGIN_EPS: f32 = 1.0;
    let near_origin =
        |p: Vec3| p.x.abs() < ORIGIN_EPS && p.y.abs() < ORIGIN_EPS && p.z.abs() < ORIGIN_EPS;
    match fallback {
        Some(fb) if near_origin(seed) && !near_origin(fb) => fb,
        _ => seed,
    }
}

#[cfg(test)]
mod tests;
