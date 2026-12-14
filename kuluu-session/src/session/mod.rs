#![deny(unused_must_use)]

use crate::blue_magic_sources::BlueMagicReceiptScope;
use crate::chat_sources::ChatReceiptScope;

pub(crate) mod event_transport;
use crate::event_bus::EventSender;
use anyhow::{anyhow, Context, Result};
use ffxi_proto::{decode, framing};
use tokio::sync::mpsc;

use crate::auth_client::AuthClient;
use crate::event_dialog::EventTrigger;
use crate::lobby_client::LobbyClient;
use crate::map_client::{self, BootstrapArgs, MapClient};
use crate::state::{
    AgentCommand, AgentEvent, BlowfishStatus, ChatChannel, ChatLine, ChatSpan, ChatSpanKind,
    Diagnostics, Entity, EntityKind, HealMode, InventoryUpdate, ItemSlot, Position, ShopItem,
    ShopState, Stage, Vec3,
};
use ffxi_dat::sysmes::{self, MesBasicDat};

mod ballista;
mod battle_log_mode;
pub(crate) use battle_log_mode::PartyRoster;
mod codec;
mod combat_popups;
mod guild_shop;
mod key_items;
pub(crate) mod level_up_hold;
mod send_cadence;
mod spell_recasts;
mod synthesis;
mod treasure;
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
    build_subpacket_equip_set, build_subpacket_fishing, build_subpacket_guild_buy,
    build_subpacket_guild_list_req, build_subpacket_guild_sell, build_subpacket_house_open,
    build_subpacket_item_move, build_subpacket_item_search, build_subpacket_item_stack,
    build_subpacket_item_use, build_subpacket_job_mastery_display, build_subpacket_layout_end,
    build_subpacket_motion, build_subpacket_myroom_job, build_subpacket_pbx,
    build_subpacket_remove_objective, build_subpacket_reqlogout, build_subpacket_reqsubmapnum,
    build_subpacket_search_comment, build_subpacket_shop_buy, build_subpacket_shop_sell_req,
    build_subpacket_shop_sell_set, build_subpacket_sit, build_subpacket_style_lock,
    build_subpacket_tracking_end, build_subpacket_tracking_list, build_subpacket_tracking_start,
    log_action_sent,
};

struct NpcNameResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    current: Option<ffxi_dat::NpcNameTable>,
}

impl NpcNameResolver {
    fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self {
            root,
            current: None,
        }
    }

    fn lookup(&mut self, npc_id: u32) -> Option<&str> {
        let root = self.root.as_ref()?;
        let (zone, _slot) = ffxi_dat::split_id(npc_id)?;

        let zone_matches = self.current.as_ref().is_some_and(|t| t.zone_id() == zone);
        if !zone_matches {
            self.current = match ffxi_dat::NpcNameTable::open(root, zone) {
                Ok(table) => Some(table),
                Err(err) => {
                    tracing::debug!(zone, error = %err, "no NPC-name DAT for zone");
                    None
                }
            };
        }
        self.current.as_ref()?.lookup_by_id(npc_id)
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
}

impl EmoteTextResolver {
    fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self { root, table: None }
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
    /// `myroom`: a MYROOM login with the `MYROOM_NONE` sentinel model still
    /// spawns at the forced origin and must skip the zoneline seed repair.
    in_myroom: bool,
    mh_2f_unlocked: Option<bool>,
    job_info: Option<crate::state::JobInfoState>,
    /// Home nation from the last s2c 0x061.
    nation: Option<u8>,
    /// The player opened the house to visitors in this zone visit.
    house_open: bool,
    /// The item number in each occupied slot, by (container, slot), from
    /// s2c 0x01F and 0x020. The item search answer reads it.
    held_items: std::collections::BTreeMap<(u8, u8), u16>,
    /// Cutscene embedded in the last 0x00A LOGIN ([`decode::ZoneInEvent`]);
    /// consumed by the keepalive loop, which must answer it with 0x05B.
    zone_in_event: Option<decode::ZoneInEvent>,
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

/// The open NPC shop window. The shop has no close packet (research/XiPackets
/// client 0x0082 GP_CLI_COMMAND_SHOP_REQ is deprecated and GM-only), so the
/// client owns the window's whole lifetime: it opens on s2c 0x03E, accumulates
/// s2c 0x03C pages, and closes on a client decision or a zone change.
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

    // The spell DAT (ROM/118/114.DAT) is zone-invariant: load it once off the
    // runtime instead of re-reading it on every zone change inside the loop.
    let (spell_table, spell_metadata) = match cfg.dat_root.clone() {
        Some(root) => tokio::task::spawn_blocking(move || {
            let legacy =
                std::sync::Arc::new(ffxi_dat::spell_info::SpellTable::open_from_root(&root));
            (Some(legacy), SpellMetadata::open(&root))
        })
        .await
        .unwrap_or((None, SpellMetadata::Missing)),
        None => (None, SpellMetadata::Missing),
    };

    let mut pending_key_items_seen = key_items::PendingKeyItemsSeen::new(resolved_char_id);
    let mut chat_receipts = ChatReceiptScope::new(true);
    let mut spawn_fallback: Option<Vec3> = None;
    emit_stage(&event_tx, Stage::MapBootstrap);
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let mut map = MapClient::connect(server_addr, current_seed).await?;
    loop {
        iteration += 1;
        let outcome = run_map_session(
            &cfg,
            &auth_session,
            &bootstrap,
            &mut map,
            cert_sha256.clone(),
            iteration,
            &handoff.world_name,
            spawn_fallback.take(),
            &mut cmd_rx,
            &event_tx,
            spell_table.clone(),
            spell_metadata.clone(),
            &mut pending_key_items_seen,
            &mut chat_receipts,
        )
        .await?;

        match outcome {
            MapOutcome::Disconnected => return Ok(()),
            MapOutcome::Reconnect {
                new_addr,
                via_zoneline,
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

                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            }
        }
    }
}

/// Retail resends the login about every 2 s for about 60 s when the map
/// server has not answered (server-side observation, kuluu-next-lg9.18.10).
const LOGIN_RETRY_PERIOD: std::time::Duration = std::time::Duration::from_secs(2);
const LOGIN_RETRY_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);

#[allow(clippy::too_many_arguments)]
async fn run_map_session(
    cfg: &Config,
    _auth_session: &crate::auth_client::AuthSession,
    bootstrap: &BootstrapArgs<'_>,
    map: &mut MapClient,
    cert_sha256: Option<String>,
    iteration: u32,
    world_name: &str,

    spawn_fallback: Option<Vec3>,
    cmd_rx: &mut mpsc::Receiver<AgentCommand>,
    event_tx: &EventSender,
    spell_table: Option<std::sync::Arc<ffxi_dat::spell_info::SpellTable>>,
    spell_metadata: SpellMetadata,
    pending_key_items_seen: &mut key_items::PendingKeyItemsSeen,
    chat_receipts: &mut ChatReceiptScope,
) -> Result<MapOutcome> {
    map.send_bootstrap(bootstrap).await?;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    map.send_bootstrap(bootstrap).await?;
    map.start_login_retry(bootstrap, LOGIN_RETRY_PERIOD, LOGIN_RETRY_WINDOW)?;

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
    let mut server_last_seq: u16 = 0;
    let mut total_subs = 0usize;
    let mut pending_event_end: Vec<(u32, u16, u16)> = Vec::new();
    let mut blue_magic_receipts = BlueMagicReceiptScope::new(iteration == 1);
    blue_magic_receipts.start(bootstrap.char_id, event_tx);
    let mut vana_clock = ServerVanaClock::default();
    // Scoped owner of everything an event script's cues change; see
    // `CutsceneScope`. Declared with the session so every exit path out of it
    // — including the bootstrap flood — releases through the same object.
    let mut cutscene = crate::event_dialog::CutsceneScope::default();
    let mut self_act_index: Option<u16> = None;
    let mut name_cache: std::collections::HashMap<u32, String> = Default::default();

    let mut target_cache: std::collections::HashMap<u16, u32> = Default::default();

    let mut kind_cache: std::collections::HashMap<u32, CachedEntityKind> = Default::default();

    let mut claim_cache: std::collections::HashMap<u32, u32> = Default::default();

    let mut npc_name_resolver = NpcNameResolver::new(cfg.dat_root.clone());
    let mut emote_text_resolver = EmoteTextResolver::new(cfg.dat_root.clone());
    let autotranslate_names = cfg
        .dat_root
        .as_deref()
        .map(ffxi_dat::autotranslate_names::InstalledNames::open_from_root)
        .unwrap_or_default();
    let area_names = crate::area_line::AreaNames::open(cfg.dat_root.as_ref());
    let mut sysmes_resolver = treasure::SysMesResolver::new(cfg.dat_root.clone());
    let mut mes_basic_resolver = MesBasicResolver::new(cfg.dat_root.clone());
    let mut treasure_pool = treasure::TreasurePool::default();

    let mut name_miss_dedup: std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    > = Default::default();
    let mut current_zone_id: u16 = 0;

    let mut self_pos = Position::default();

    let mut self_pos_seeded = false;

    // Set by drain_zone_flood when ENTERZONE (s2c 0x008) lands inside a flood;
    // consumed by keepalive_loop to fire the post-GAMEOK handshake.
    // vendor/server/src/map/packets/s2c/0x008_enterzone.cpp
    let mut enterzone_seen = false;

    let mut flood_in_mog_house = false;

    let mut mog = SelfMogState::default();

    let mut flood_shop = ShopSession::default();
    let mut spell_recasts =
        ReceivedSpellRecasts::new(bootstrap.char_id, spell_metadata, event_tx.clone());

    let mut flood_zone_messages: Vec<(u16, Vec<u8>)> = Vec::new();
    // The character's config word, seeded by the login packet inside the flood and refreshed by
    // each s2c 0x0B4; a toggle command reads it (see `track_config_word`).
    let mut config_flags: u32 = 0;
    // The race byte of the character's own appearance, from s2c 0x051 (see `track_self_race`).
    let mut self_race: Option<u8> = None;
    let self_login_received = drain_zone_flood(
        map,
        flood_deadline,
        false,
        None,
        &mut server_last_seq,
        &mut total_subs,
        &mut self_pos_seeded,
        &mut enterzone_seen,
        event_tx,
        &mut pending_event_end,
        &mut cutscene,
        bootstrap.char_id,
        bootstrap.char_name,
        &mut self_act_index,
        &mut name_cache,
        &mut target_cache,
        &mut kind_cache,
        &mut claim_cache,
        &mut name_miss_dedup,
        &mut current_zone_id,
        &mut self_pos,
        &mut npc_name_resolver,
        &mut emote_text_resolver,
        &autotranslate_names,
        &mut sysmes_resolver,
        &mut mes_basic_resolver,
        &mut treasure_pool,
        &mut flood_in_mog_house,
        &mut mog,
        &mut flood_shop,
        &mut spell_recasts,
        spawn_fallback,
        &mut flood_zone_messages,
        chat_receipts,
        &mut blue_magic_receipts,
        &mut vana_clock,
        &mut config_flags,
        &mut self_race,
    )
    .await;
    tracing::info!(
        iteration,
        total_subs,
        server_last_seq,
        self_pos_seeded,
        "zone-in flood drained"
    );
    // The self-position seed (CHAR_PC) is the only hard bootstrap requirement:
    // without it we cannot seed outbound POS. The s2c 0x00A LOGIN (vendor/server/
    // src/map/packets/c2s/0x00a_login.cpp GP_CLI_COMMAND_LOGIN::process) carries
    // the voyage timing but rides a second datagram behind the zone-in burst, so
    // it is not a hard gate — if it did not land in the pre-GAMEOK drain it is
    // still processed opportunistically by the keepalive loop (handle_sub_packet).
    if !self_pos_seeded {
        tracing::warn!(
            iteration,
            current_zone_id,
            "zone-in flood ended without a self-position seed (no CHAR_PC for self \
             before deadline) — outbound POS suppressed until a CHAR_PC for self lands"
        );
    }
    if !self_login_received {
        tracing::info!(
            iteration,
            total_subs,
            server_sync = server_last_seq,
            "self 0x00A LOGIN not in the pre-GAMEOK drain (voyage timing deferred \
             to the keepalive loop)"
        );
    }

    let mut sub_seq: u16 = map_client::BOOTSTRAP_SUB_SYNC.wrapping_add(1);

    /// Each c2s below is followed by a quiescence drain of the server's reply:
    /// parse() advances server_packet_id once per processed c2s and stamps that
    /// value on its response, so the next send must carry the ack observed in
    /// that reply — firing back-to-back with one captured ack gets every send
    /// after the first eaten by the retransmit guard above.
    macro_rules! quiesce {
        () => {
            drain_zone_flood(
                map,
                std::time::Instant::now() + FLOOD_DRAIN_CAP,
                true,
                Some(server_last_seq),
                &mut server_last_seq,
                &mut total_subs,
                &mut self_pos_seeded,
                &mut enterzone_seen,
                event_tx,
                &mut pending_event_end,
                &mut cutscene,
                bootstrap.char_id,
                bootstrap.char_name,
                &mut self_act_index,
                &mut name_cache,
                &mut target_cache,
                &mut kind_cache,
                &mut claim_cache,
                &mut name_miss_dedup,
                &mut current_zone_id,
                &mut self_pos,
                &mut npc_name_resolver,
                &mut emote_text_resolver,
                &autotranslate_names,
                &mut sysmes_resolver,
                &mut mes_basic_resolver,
                &mut treasure_pool,
                &mut flood_in_mog_house,
                &mut mog,
                &mut flood_shop,
                &mut spell_recasts,
                spawn_fallback,
                &mut flood_zone_messages,
                chat_receipts,
                &mut blue_magic_receipts,
                &mut vana_clock,
                &mut config_flags,
                &mut self_race,
            )
            .await;
        };
    }

    // The server ignores these requests until it has placed the character in
    // the zone, and its first zone-in datagram follows that step. A slow zone
    // load can outlast the drain; the keepalive loop then sends the requests
    // after its first fresh datagram.
    let zone_in_requests_deferred = total_subs == 0;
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
        // The reference sends no 0x076 on a zone hop; the server pushes the party
        // roster itself, so only the first zone-in asks for it.
        if iteration > 1 {
            tracing::info!("zone hop; the server pushes the roster, no 0x076 GROUP_LIST_REQ");
        } else if pending_event_end.is_empty() && !mog.zone_in_event_queued() {
            payload.extend(build_subpacket_group_list_req(sub_seq));
            sub_seq = sub_seq.wrapping_add(1);
        } else {
            group_list_deferred = true;
            tracing::info!(
                pending_events = pending_event_end.len(),
                "in-event at zone-in; deferring 0x076 GROUP_LIST_REQ until the event clears"
            );
        }
        // c2s 0x061 requests the local player's status block, the only source of
        // group data on zone-in for a solo player.
        payload.extend(build_subpacket_clistatus(sub_seq));
        sub_seq = sub_seq.wrapping_add(1);
        // The reference sends c2s 0x118 with Active right after 0x061 at every
        // zone-in, even when the server holds Inactive; the server answers with
        // a second status set that carries the final Unity chat preference.
        payload.extend(build_subpacket_unity_chat_setting(sub_seq, true));
        sub_seq = sub_seq.wrapping_add(1);
        map.send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
            .await?;
        tracing::info!(
            sub_seq,
            ack = server_last_seq,
            "sent 0x00C GAMEOK, 0x076, 0x061 CLISTATUS and 0x118 in one datagram (zone-in)"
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
    let pending_in_zone = if self_pos_seeded {
        announcement.publish(
            event_tx,
            &mog,
            current_zone_id,
            accepted_link_diagnostics(map, server_last_seq, sub_seq, 0),
        );
        None
    } else {
        tracing::warn!("bootstrap completed without a self position seed; InZone waits for it");
        Some(announcement)
    };

    keepalive_loop(
        map,
        sub_seq,
        server_last_seq,
        pending_event_end,
        group_list_deferred,
        zone_in_requests_deferred,
        iteration > 1,
        cutscene,
        bootstrap.char_id,
        bootstrap.char_name.to_string(),
        current_zone_id,
        self_act_index,
        cmd_rx,
        event_tx.clone(),
        cfg.event_end,
        name_cache,
        target_cache,
        kind_cache,
        claim_cache,
        name_miss_dedup,
        self_pos,
        self_pos_seeded,
        enterzone_seen,
        pending_in_zone,
        npc_name_resolver,
        emote_text_resolver,
        autotranslate_names,
        sysmes_resolver,
        mes_basic_resolver,
        treasure_pool,
        mog,
        flood_zone_messages,
        spell_table,
        spell_recasts,
        crate::search_client::SearchEndpoint {
            host: cfg.server.clone(),
            port: cfg.search_port,
        },
        pending_key_items_seen,
        chat_receipts,
        blue_magic_receipts,
        vana_clock,
        config_flags,
        self_race,
        iteration == 1,
    )
    .await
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
    /// certificate digest.
    fn publish(self, event_tx: &EventSender, mog: &SelfMogState, zone: u16, link: Diagnostics) {
        emit_stage(event_tx, Stage::InZone);
        let mog_entry = mog.in_myroom.then(|| {
            let second_floor = mog
                .myroom
                .as_ref()
                .is_some_and(|room| room.sub_map == decode::ServerLoginMyroom::SUB_MAP_2F);
            if second_floor {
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
        let _ = event_tx.send(AgentEvent::Diagnostics {
            diagnostics: Diagnostics {
                cert_sha256: self.cert_sha256,
                ..link
            },
        });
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
#[allow(clippy::too_many_arguments)]
async fn drain_zone_flood(
    map: &MapClient,
    deadline: std::time::Instant,
    break_on_idle: bool,
    ack_at_send: Option<u16>,
    server_last_seq: &mut u16,
    total_subs: &mut usize,
    self_pos_seeded: &mut bool,
    enterzone_seen: &mut bool,
    event_tx: &EventSender,
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    self_char_id: u32,
    self_char_name: &str,
    self_act_index: &mut Option<u16>,
    name_cache: &mut std::collections::HashMap<u32, String>,
    target_cache: &mut std::collections::HashMap<u16, u32>,
    kind_cache: &mut std::collections::HashMap<u32, CachedEntityKind>,
    claim_cache: &mut std::collections::HashMap<u32, u32>,
    name_miss_dedup: &mut std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    >,
    current_zone_id: &mut u16,
    self_pos: &mut Position,
    npc_name_resolver: &mut NpcNameResolver,
    emote_text: &mut EmoteTextResolver,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    sysmes: &mut treasure::SysMesResolver,
    mes_basic: &mut MesBasicResolver,
    pool: &mut treasure::TreasurePool,
    was_in_mog_house: &mut bool,
    mog: &mut SelfMogState,
    shop: &mut ShopSession,
    spell_recasts: &mut ReceivedSpellRecasts,
    zoneline_spawn_fallback: Option<Vec3>,
    flood_zone_messages: &mut Vec<(u16, Vec<u8>)>,
    chat_receipts: &mut ChatReceiptScope,
    blue_magic_receipts: &mut BlueMagicReceiptScope,
    vana_clock: &mut ServerVanaClock,
    config_flags: &mut u32,
    self_race: &mut Option<u8>,
) -> bool {
    let mut self_login_received = false;
    while std::time::Instant::now() < deadline {
        match tokio::time::timeout(std::time::Duration::from_millis(500), map.recv_decrypted())
            .await
        {
            Ok(Ok(buf)) => {
                let header = framing::Header::read(&buf[..framing::FFXI_HEADER_SIZE]);
                *server_last_seq = header.id_and_size;
                for sub in framing::walk_sub_packets(&buf[framing::FFXI_HEADER_SIZE..]).flatten() {
                    *total_subs += 1;
                    if ZONE_MESSAGE_OPCODES.contains(&sub.opcode) {
                        if flood_zone_messages.len() < FLOOD_ZONE_MESSAGE_MAX {
                            flood_zone_messages.push((sub.opcode, sub.data.to_vec()));
                        } else {
                            tracing::warn!(
                                opcode = format!("{:#05X}", sub.opcode),
                                "zone-message flood buffer full; dropping zone message"
                            );
                        }
                        continue;
                    }
                    if sub.opcode == ffxi_proto::map::s2c::LOGIN {
                        self_login_received |= decode::ServerLogin::decode(sub.data)
                            .is_ok_and(|login| login.unique_no == self_char_id);
                    }
                    track_config_word(sub.opcode, sub.data, config_flags);
                    track_self_race(sub.opcode, sub.data, self_race);
                    // GP_CLI_COMMAND_GAMEOK::process answers c2s 0x00C with ENTERZONE
                    // first (vendor/server/src/map/packets/c2s/0x00c_gameok.cpp), so on a
                    // fast link it lands inside this post-GAMEOK drain instead of the
                    // keepalive loop. Record it here; the in-loop check still covers slow links.
                    if sub.opcode == ffxi_proto::map::s2c::ENTERZONE {
                        *enterzone_seen = true;
                    }
                    handle_sub_packet(
                        &sub,
                        event_tx,
                        pending_event_end,
                        cutscene,
                        self_char_id,
                        self_char_name,
                        self_act_index,
                        name_cache,
                        target_cache,
                        kind_cache,
                        claim_cache,
                        name_miss_dedup,
                        current_zone_id,
                        self_pos,
                        self_pos_seeded,
                        npc_name_resolver,
                        emote_text,
                        autotranslate_names,
                        sysmes,
                        mes_basic,
                        pool,
                        was_in_mog_house,
                        mog,
                        shop,
                        spell_recasts,
                        zoneline_spawn_fallback,
                        chat_receipts,
                        blue_magic_receipts,
                        vana_clock,
                    );
                }
                sysmes.release_held(event_tx);
                // Post-send quiesce: the server's id only advances when it accepts one of our c2s
                // (vendor/server/src/map/map_networking.cpp MapNetworking::parse), so any datagram stamped differently
                // from the ack we just sent proves acceptance — break instead of waiting for idle.
                // Waiting for idle in a busy zone runs the full FLOOD_DRAIN_CAP with zero c2s sent,
                // and LSB flips isLinkDead at 5 s of c2s silence (vendor/server/src/map/
                // map_session_container.cpp MapSessionContainer::cleanupSessions) — marking us disconnecting mid-zone-in.
                if ack_at_send.is_some_and(|ack| *server_last_seq != ack) {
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
                if should_break_flood(break_on_idle, *self_pos_seeded) {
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

fn track_config_word(opcode: u16, body: &[u8], config_flags: &mut u32) {
    let word = match opcode {
        ffxi_proto::map::s2c::LOGIN => decode::ServerLogin::config_word(body),
        ffxi_proto::map::s2c::CONFIG_FLAGS => body
            .get(0..4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap())),
        _ => None,
    };
    if let Some(word) = word {
        *config_flags = word;
    }
}

fn classify_char_npc(
    look_size: Option<u16>,
    act_index: u16,
    owned_by_pc: bool,
    monster_flag: bool,
) -> EntityKind {
    let dynamic_targid = (0x700..=0x8FF).contains(&act_index);
    match look_size {
        // Standard monster meshes split mob/NPC the same way the retail client
        // does: Flags1.MonsterFlag (see research/XiPackets/world/server/0x000E). LSB has
        // no literal flag — vendor/server/src/map/packets/entity_update.cpp writes
        // the STATUS_TYPE enum into that byte, so the bit reads set for mobs
        // (allegiance MOB spawn as STATUS_TYPE::UPDATE) and clear for NPCs
        // (npc_list status NORMAL) and other players (forced NORMAL).
        Some(0) | Some(5) | Some(6) => {
            if owned_by_pc {
                EntityKind::Pet
            } else if monster_flag || dynamic_targid {
                EntityKind::Mob
            } else {
                EntityKind::Npc
            }
        }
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
    event_tx: &EventSender,
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    self_char_id: u32,

    self_char_name: &str,
    self_act_index: &mut Option<u16>,
    name_cache: &mut std::collections::HashMap<u32, String>,

    target_cache: &mut std::collections::HashMap<u16, u32>,

    kind_cache: &mut std::collections::HashMap<u32, CachedEntityKind>,

    claim_cache: &mut std::collections::HashMap<u32, u32>,

    name_miss_dedup: &mut std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    >,

    current_zone_id: &mut u16,

    self_pos: &mut Position,

    self_pos_seeded: &mut bool,

    npc_name_resolver: &mut NpcNameResolver,

    emote_text: &mut EmoteTextResolver,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,

    sysmes: &mut treasure::SysMesResolver,

    mes_basic: &mut MesBasicResolver,

    pool: &mut treasure::TreasurePool,

    was_in_mog_house: &mut bool,

    mog: &mut SelfMogState,

    shop: &mut ShopSession,

    spell_recasts: &mut ReceivedSpellRecasts,
    zoneline_spawn_fallback: Option<Vec3>,
    chat_receipts: &mut ChatReceiptScope,
    blue_magic_receipts: &mut BlueMagicReceiptScope,
    vana_clock: &mut ServerVanaClock,
) {
    use ffxi_proto::map::s2c;
    chat_receipts.observe(self_char_id, sub.opcode, sub.data, event_tx);
    blue_magic_receipts.observe(sub.opcode, sub.data, event_tx);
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
    if let Some(words) = config.and_then(decode::player_chat_filter_words) {
        let _ = event_tx.send(AgentEvent::ChatFilterWordsReceived { words });
    }
    match sub.opcode {
        s2c::ENTERZONE => {
            if let Ok(visited) = decode::VisitedZones::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::ZonesVisitedReceived {
                    bits: visited.bytes().to_vec(),
                });
            }
        }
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
                chat_receipts.party_mut().clear();
                // Presence for an event's participant load is per zone.
                kind_cache.clear();
                *current_zone_id = login.zone_no;
                mog.house_open = false;
                let head = login.pos_head;

                // The retail shop table lives in GC_ZONE
                // (research/XIClient GC_ZONE::gcShop), so a zone change takes
                // the vendor and their stock with it.
                shop.close(event_tx);
                shop.last_talk_target = 0;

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
                if let Some(ev) = login.zone_in_event {
                    tracing::info!(
                        event_id = ev.event_para,
                        event_zone = ev.event_num,
                        event_mode = ev.event_mode,
                        "0x00A LOGIN carries a zone-in cutscene"
                    );
                    mog.zone_in_event = login.zone_in_event;
                }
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

                if login.unique_no == self_char_id {
                    chat_receipts.login(self_char_id, login.zone_no, event_tx);
                    blue_magic_receipts.login(self_char_id, login.zone_no, sub.data, event_tx);
                } else {
                    blue_magic_receipts.retire(event_tx);
                }
                spell_recasts.login(login.unique_no, login.zone_no, std::time::Instant::now());
                if login.unique_no != 0 && login.unique_no == self_char_id {
                    if let Some(form_word) = login.self_login_form {
                        let _ = event_tx.send(AgentEvent::SelfLoginFormReceived {
                            char_id: login.unique_no,
                            form_word,
                        });
                    }
                }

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
                            char_flags: login.graph_size().map(|graph_size| decode::CharFlags {
                                graph_size,
                                ..Default::default()
                            }),
                            status: 0,
                            mount_id: None,
                            monstrosity: None,
                            job_master_display: None,
                        },

                        pos_present: true,
                    });

                    let _ = event_tx.send(AgentEvent::PositionChanged { pos: *self_pos });
                }
            }
        }
        op @ (s2c::CHAR_PC | s2c::CHAR_NPC) => {
            if let Ok(head) =
                decode::PosHead::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if decode::PosHead::is_entity_despawn(op, sub.data) {
                    claim_cache.remove(&head.unique_no);
                    kind_cache.remove(&head.unique_no);
                    let _ = event_tx.send(AgentEvent::EntityRemoved { id: head.unique_no });
                    if head.unique_no == self_char_id {
                        spell_recasts.invalidate(std::time::Instant::now());
                    }
                    return;
                }
                let kind = if op == s2c::CHAR_PC {
                    EntityKind::Pc
                } else {
                    const LOOK_SIZE_OFFSET: usize = 0x2C;
                    // LSB byte 0x20: STATUS_TYPE enum, read by the client as
                    // Flags1.MonsterFlag (bit 0). Always written, so it is
                    // present even on position-only ticks.
                    const MONSTER_FLAG_OFFSET: usize = 0x1C;
                    let look_size = sub
                        .data
                        .get(LOOK_SIZE_OFFSET..LOOK_SIZE_OFFSET + 2)
                        .map(|s| u16::from_le_bytes([s[0], s[1]]));
                    let owned_by_pc = head.send_flag & UPDATE_HP != 0
                        && (sub.data.get(PET_OWNER_FLAGS_OFFSET).copied().unwrap_or(0)
                            & PET_OWNED_BY_PC)
                            != 0;
                    let monster_flag =
                        sub.data.get(MONSTER_FLAG_OFFSET).copied().unwrap_or(0) & MONSTER_FLAG != 0;
                    // Position-only packets omit the ownership flag; only a General update can revoke it.
                    let owned_by_pc = owned_by_pc
                        || (head.send_flag & UPDATE_HP == 0
                            && kind_cache
                                .get(&head.unique_no)
                                .is_some_and(|cached| cached.kind == EntityKind::Pet));
                    let kind =
                        classify_char_npc(look_size, head.act_index, owned_by_pc, monster_flag);
                    if matches!(look_size, Some(0) | Some(5) | Some(6)) {
                        tracing::debug!(
                            target: "entity_classify",
                            id = head.unique_no,
                            monster_flag,
                            status = sub.data.get(MONSTER_FLAG_OFFSET).copied().unwrap_or(0),
                            ?kind,
                            "CHAR_NPC standard-model classify"
                        );
                    }
                    kind
                };

                let trust = (op == s2c::CHAR_NPC && head.send_flag & UPDATE_HP != 0)
                    .then(|| decode::CharFlags::from_pos_head(&head, None).trust);
                kind_cache
                    .entry(head.unique_no)
                    .and_modify(|existing| {
                        if !matches!(kind, EntityKind::Other) {
                            existing.kind = kind;
                        }
                        if op == s2c::CHAR_PC {
                            existing.trust = false;
                        } else if let Some(trust) = trust {
                            existing.trust = trust;
                        }
                        existing.act_index = head.act_index;
                        existing.spawn_bits |= head.send_flag;
                    })
                    .or_insert(CachedEntityKind {
                        kind,
                        trust: trust.unwrap_or(false),
                        act_index: head.act_index,
                        spawn_bits: head.send_flag,
                    });
                if op == s2c::CHAR_PC && head.unique_no == self_char_id {
                    *self_act_index = Some(head.act_index);

                    let raw_pos = Vec3 {
                        x: head.x,
                        y: head.y,
                        z: head.z,
                    };
                    let seed_pos = spawn_seed_pos(raw_pos, zoneline_spawn_fallback, mog.in_myroom);
                    *self_pos = Position {
                        pos: seed_pos,
                        heading: head.dir,
                        ..*self_pos
                    };

                    *self_pos_seeded = true;

                    tracing::info!(
                        unique_no = head.unique_no,
                        self_char_id,
                        send_flag = format!("0x{:02x}", head.send_flag),
                        fallback_applied = seed_pos != raw_pos,
                        pos = format!("({:.1},{:.1},{:.1})", seed_pos.x, seed_pos.y, seed_pos.z),
                        heading = head.dir,
                        "self_pos seeded from CHAR_PC for self"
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

                // Retail resolves static NPC names from the zone's NPC-name
                // DAT by id and IGNORES the wire name field for them -- on the
                // wire that field carries the door FourCC for doors ("_6i3")
                // and the internal script name for helpers ("blank"). DAT
                // first; wire only as fallback for ids the DAT does not cover.
                // ffxi-dat/src/npc_names.rs
                let name = if op == s2c::CHAR_NPC {
                    npc_name_resolver
                        .lookup(head.unique_no)
                        .map(str::to_string)
                        .or(wire_name)
                } else {
                    wire_name
                };

                target_cache.insert(head.act_index, head.unique_no);

                let name = name.as_deref().map(entity_display_name);
                if let Some(n) = name.as_ref() {
                    if !n.is_empty() {
                        name_cache.insert(head.unique_no, n.clone());
                    }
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

                let look = if op == s2c::CHAR_NPC {
                    decode::LookData::decode_char_npc(sub.data)
                } else if op == s2c::CHAR_PC {
                    decode::LookData::decode_char_pc(sub.data)
                } else {
                    None
                };

                const UPDATE_HP: u8 = 0x04;
                let npc_state = (send_flag & UPDATE_HP != 0)
                    .then(|| match op {
                        s2c::CHAR_NPC => decode::NpcState::decode_char_npc(sub.data),
                        s2c::CHAR_PC => decode::NpcState::decode_char_pc(sub.data),
                        _ => None,
                    })
                    .flatten();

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
                if op == s2c::CHAR_NPC {
                    chat_receipts.level_ups_mut().note_status(
                        std::time::Instant::now(),
                        head.unique_no,
                        status,
                    );
                }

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

                const UPDATE_POS: u8 = 0x01;
                let pos_present = send_flag & UPDATE_POS != 0;
                // sendflags_t.Model (bit 4) — the Model block that carries
                // MonstrosityFlags. Distinct from General/UPDATE_HP, which does not
                // refresh it (vendor/server/src/map/packets/entity_update.cpp sendflags_t).
                const UPDATE_MODEL: u8 = 0x10;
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
                        // MonstrosityFlags rides the Model block, not General —
                        // char_update.cpp writes it only under `SendFlg.Model`. PC-only:
                        // 0x0E has no such field.
                        monstrosity: (op == s2c::CHAR_PC && send_flag & UPDATE_MODEL != 0)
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
                    },
                    pos_present,
                });
                if op == s2c::CHAR_PC {
                    if let Some(pet) = decode::PosHead::pc_pet_index(sub.data) {
                        let _ = event_tx.send(AgentEvent::EntityPetSet {
                            owner_act_index: head.act_index,
                            pet_act_index: (pet != 0).then_some(pet),
                        });
                    }
                }
            }
        }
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
                            name: Some(entity_display_name(&name)),

                            kind: None,
                            hp_pct: None,
                            allegiance: None,
                            new_character: None,
                            mentor: None,
                            anonymous: None,
                            away: None,
                        });
                    }
                }
            }
            Some(decode::CharSync::SUB_TYPE) => {
                if let Ok(sync) = decode::CharSync::decode(sub.data)
                    .inspect_err(|e| warn_decode_err(sub.opcode, e))
                {
                    // The 2F bit is meaningful only on the SELF sync
                    // (vendor/server/src/map/packets/char_sync.cpp CCharSyncPacket::CCharSyncPacket).
                    if sync.id == self_char_id {
                        if let Some(unlocked) = sync.mh_2f_unlocked {
                            mog.mh_2f_unlocked = Some(unlocked);
                            let _ = event_tx.send(AgentEvent::MogHouse2fUnlockUpdated { unlocked });
                        }
                        if let Some(guest) = sync.mog_house_guest {
                            let _ = event_tx.send(AgentEvent::MogHouseGuestUpdated { guest });
                        }
                    }
                }
            }
            _ => {}
        },
        s2c::ENTITY_UPDATE2 => {
            if let Ok(pet) =
                decode::PetSync::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::OwnPetSynced {
                    targid: (pet.pet_targid != 0).then_some(pet.pet_targid),
                });
                if pet.pet_targid != 0 {
                    let _ = event_tx.send(AgentEvent::EntityPatched {
                        id: None,
                        act_index: Some(pet.pet_targid),
                        name: pet.name.as_deref().map(entity_display_name),
                        kind: Some(EntityKind::Pet),
                        hp_pct: Some(pet.hp_pct),
                        allegiance: None,
                        new_character: None,
                        mentor: None,
                        anonymous: None,
                        away: None,
                    });
                }
            }
        }
        op @ (s2c::BATTLE_MESSAGE | s2c::BATTLE_MESSAGE2) => {
            let is_029 = op == s2c::BATTLE_MESSAGE;
            let mut events: Vec<AgentEvent> = decode_battle_message(
                sub.data,
                name_cache,
                kind_cache,
                is_029,
                mes_basic.table(),
                self_char_id,
                chat_receipts.party(),
            )
            .into_iter()
            .map(|line| AgentEvent::ChatLine { line })
            .collect();
            events.extend(battle_message_audio_event(sub.data, is_029));
            match battle_message_number(sub.data) {
                Some((actor_id, level_up_hold::LEVEL_UP_MESSAGE)) => {
                    chat_receipts.level_ups_mut().hold(
                        std::time::Instant::now(),
                        actor_id,
                        kind_cache.contains_key(&actor_id),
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
        s2c::SHOP_LIST => {
            if let Some(page) = decode_shop_list(sub.data) {
                // A list without a preceding SHOP_OPEN still opens the window:
                // LSB always pairs them (lua_base_entity.cpp sendMenu case 2),
                // but the list alone is what has the stock.
                let open = shop.open.get_or_insert_with(|| ShopState {
                    opened: true,
                    vendor_id: shop.last_talk_target,
                    ..Default::default()
                });
                merge_shop_page(open, page);
                shop.publish(event_tx);
            }
        }
        s2c::SHOP_SELL => {
            if let Some((price, item_index, count)) = decode_shop_sell(sub.data) {
                let Some(request) = shop.appraisal_request(item_index) else {
                    return;
                };
                let item_no = request.item_no;
                let count = if count == 0 { request.quantity } else { count };
                let _ = event_tx.send(AgentEvent::ShopSellAppraisal {
                    price,
                    item_index,
                    count,
                    item_no,
                });
                if let Some(open) = shop.open.as_mut() {
                    open.pending_sale = Some(crate::state::ShopSale {
                        item_index,
                        item_no,
                        unit_price: price,
                        count,
                    });
                }
                shop.publish(event_tx);
            }
        }
        s2c::SHOP_BUY => {
            // The reference prints the purchase line on this reply; the
            // server sends no message packet for a purchase.
            let lines = decode_shop_buy(sub.data).and_then(|(index, count)| {
                let item_no = shop
                    .open
                    .as_ref()?
                    .items
                    .iter()
                    .find(|item| u16::from(item.shop_index) == index)?
                    .item_no;
                sysmes.trade_line(sysmes::shop::BUY, item_no, count)
            });
            for line in lines.into_iter().flatten() {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::GUILD_OPEN => guild_shop::open(shop, sub.data, sysmes, event_tx),
        s2c::GUILD_BUYLIST => guild_shop::list(shop, guild_shop::Side::Buy, sub.data, event_tx),
        s2c::GUILD_SELLLIST => guild_shop::list(shop, guild_shop::Side::Sell, sub.data, event_tx),
        s2c::GUILD_BUY => {
            guild_shop::traded(shop, guild_shop::Side::Buy, sub.data, sysmes, event_tx)
        }
        s2c::GUILD_SELL => {
            guild_shop::traded(shop, guild_shop::Side::Sell, sub.data, sysmes, event_tx)
        }
        s2c::SHOP_OPEN => {
            if let Some(expected_items) = decode_shop_open(sub.data) {
                shop.open = Some(ShopState {
                    opened: true,
                    expected_items,
                    vendor_id: shop.last_talk_target,
                    ..Default::default()
                });
                shop.pending_sell = None;
                shop.publish(event_tx);
            }
        }
        s2c::BATTLE2 => {
            if combat_log_enabled() {
                battle2_debug_dump(sub.data);
            }
            if let Some(h) = decode_battle2_header(sub.data) {
                tracing::debug!(target: "combat", header = ?h, "BATTLE2");
                let _ = event_tx.send(AgentEvent::ActionStarted {
                    actor_id: h.actor_id,
                    action_id: h.action_id,
                    action_kind: h.action_kind,
                    target_id: h.primary_target_id,
                    result: h.first_result,
                    animation: h.animation,
                    first_value: h.first_value,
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
            for line in decode_battle2_action(
                sub.data,
                name_cache,
                kind_cache,
                mes_basic.table(),
                self_char_id,
                chat_receipts.party(),
            ) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
            if let Some((actor_id, hits)) = decode_battle2_knockbacks(sub.data) {
                let _ = event_tx.send(AgentEvent::Knockbacks { actor_id, hits });
            }
            if let Some(effect) = decode_battle2_additional_effect(sub.data) {
                let _ = event_tx.send(AgentEvent::AdditionalEffect(effect));
            }
            if let Some((actor_id, action_kind, results)) =
                combat_popups::decode_battle2_popups(sub.data)
            {
                let _ = event_tx.send(AgentEvent::CombatPopups {
                    actor_id,
                    action_kind,
                    results,
                });
            }
        }
        s2c::ASSIST => {
            if let Ok(a) =
                decode::Assist::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::TargetChanged {
                    target_id: a.target(),
                });
            }
        }
        s2c::MOTIONMES => {
            if let Ok(m) =
                decode::MotionMes::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::EntityEmoted {
                    actor_id: m.cas_unique_no,
                    actor_index: m.cas_act_index,
                    target_id: m.tar_unique_no,
                    target_index: m.tar_act_index,
                    emote_id: m.mes_num,
                    param: m.param,
                    mode: m.mode,
                });
                // Bell already arrives as Motion ("No emote text for /bell",
                // 0x05a_motionmes.cpp GP_SERV_COMMAND_MOTIONMES::GP_SERV_COMMAND_MOTIONMES), so mode alone gates the text.
                if m.mode != ffxi_proto::map::emote::mode::MOTION {
                    let _ = event_tx.send(AgentEvent::ChatLine {
                        line: emote_chat_line(
                            &m,
                            self_char_id,
                            self_char_name,
                            name_cache,
                            kind_cache,
                            emote_text,
                        ),
                    });
                }
            }
        }
        s2c::EMOTE_LIST => {
            if let Ok(e) =
                decode::EmoteList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::EmoteListUpdated {
                    job_bits: e.job_bits,
                    chair_bits: e.chair_bits,
                });
            }
        }
        s2c::MUSIC => {
            if sub.data.len() >= 4 {
                let slot = u16::from_le_bytes([sub.data[0], sub.data[1]]) as u8;
                let track_id = u16::from_le_bytes([sub.data[2], sub.data[3]]);
                tracing::info!(slot, track_id, "0x05F MUSIC packet");
                let _ = event_tx.send(AgentEvent::MusicChanged { slot, track_id });
            }
        }
        s2c::MUSIC_VOLUME => {
            if sub.data.len() >= 4 {
                let slot = u16::from_le_bytes([sub.data[0], sub.data[1]]) as u8;
                let volume = u16::from_le_bytes([sub.data[2], sub.data[3]]) as u8;
                tracing::info!(slot, volume, "0x060 MUSIC_VOLUME packet");
                let _ = event_tx.send(AgentEvent::MusicVolumeChanged { slot, volume });
            }
        }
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
                    // The server's animation byte carries our fishing macro-state. A fresh
                    // FISHING_START also brings the hook delay; feed both to the machine.
                    if cs.server_status == decode::animation::FISHING_START {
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
                    let _ = event_tx.send(AgentEvent::SelfServerStatus {
                        status: cs.server_status,
                        mount_id: cs.mount_id,
                    });
                    // Self allegiance rides this packet, not 0x0D — the server
                    // skips its own char update (zone_entities.cpp), and the
                    // nameplate's belligerence colour keys off Flags2.BallistaFlg.
                    let _ = event_tx.send(AgentEvent::EntityPatched {
                        id: Some(self_char_id),
                        act_index: None,
                        name: None,
                        kind: None,
                        hp_pct: None,
                        allegiance: Some(cs.allegiance),
                        new_character: Some(cs.new_character),
                        mentor: Some(cs.mentor),
                        anonymous: Some(cs.anonymous),
                        away: Some(cs.away),
                    });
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
        s2c::FISH => {
            if let Ok(f) =
                decode::FishPacket::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::FishHooked { params: f.into() });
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
        s2c::CLISTATUS => {
            if let Ok(cs) =
                decode::CliStatus::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if self_char_id != 0 {
                    let _ = event_tx.send(AgentEvent::SelfCliStatusJobsReceived {
                        char_id: self_char_id,
                        jobs: kuluu_snapshot::CliStatusJobContext {
                            main_job: cs.mjob_no,
                            main_level: cs.mjob_lv,
                            sub_job: cs.sjob_no,
                            sub_level: cs.sjob_lv,
                        },
                    });
                    let _ = event_tx.send(AgentEvent::SelfCliStatusMainJobReceived {
                        char_id: self_char_id,
                        main_job: cs.mjob_no,
                    });
                }
                mog.nation = Some(cs.nation);
                if let Ok(evaluation) = ffxi_proto::unity_info::UnityEvaluation::decode(sub.data) {
                    let _ = event_tx.send(AgentEvent::UnityEvaluationReceived { evaluation });
                }
                let _ = event_tx.send(AgentEvent::CharStatsUpdated {
                    stats: crate::state::CharStatsRaw {
                        hp_max: cs.hp_max,
                        mp_max: cs.mp_max,
                        bp_base: cs.bp_base,
                        bonus: cs.bp_adj,
                        attack: cs.attack,
                        defense: cs.defense,
                        resist: cs.def_elem,
                        ilvl: cs.ilvl,
                        exp: cs.exp_now,
                        exp_next: cs.exp_next,
                        su_level: cs.su_lv,
                        nation: cs.nation,
                        rank: cs.rank,
                        mastery_job: cs.mastery.job_no,
                        master_level: cs.mastery.level,
                        mastery_flags: cs.mastery.flags,
                        exemplar_points: cs.mastery.exemplar_points,
                        exemplar_next: cs.mastery.exemplar_next,
                    },
                });
            }
        }
        s2c::ITEM_TRADE_REQ => {
            if let Ok(req) = decode::TradeRequest::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::TradeRequested {
                    id: req.unique_no,
                    act_index: req.act_index,
                });
            }
        }
        s2c::ITEM_TRADE_RES => {
            if let Ok(res) = decode::TradeResult::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                use decode::TradeResultKind as K;
                let kind = match res.kind {
                    K::Start => 0,
                    K::Cancel => 1,
                    K::Make => 2,
                    K::MakeCancel => 3,
                    K::End => 9,
                    K::Error(raw) => raw,
                };
                let _ = event_tx.send(AgentEvent::TradeResult {
                    id: res.unique_no,
                    act_index: res.act_index,
                    kind,
                });
            }
        }
        s2c::ITEM_TRADE_LIST | s2c::ITEM_TRADE_MYLIST => {
            let mine = sub.opcode == s2c::ITEM_TRADE_MYLIST;
            let slot = if mine {
                decode::TradeSlot::decode_mine(sub.data)
            } else {
                decode::TradeSlot::decode_theirs(sub.data)
            };
            if let Ok(slot) = slot.inspect_err(|e| warn_decode_err(sub.opcode, e)) {
                let _ = event_tx.send(AgentEvent::TradeSlot {
                    mine,
                    trade_index: slot.trade_index,
                    item_no: slot.item_no,
                    count: slot.count,
                    inv_index: slot.inv_index,
                });
            }
        }
        s2c::CONQUEST => {
            if let Ok(response) = decode::ConquestResponse::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                use decode::ConquestControl as Source;
                use kuluu_snapshot::ConquestControl as Target;
                let controls = response.controls.map(|value| match value {
                    Source::Neutral => Target::Neutral,
                    Source::SanDOria => Target::SanDOria,
                    Source::Bastok => Target::Bastok,
                    Source::Windurst => Target::Windurst,
                    Source::Beastmen => Target::Beastmen,
                    Source::Unknown(raw) => Target::Unknown(raw),
                });
                let _ = event_tx.send(AgentEvent::ConquestUpdated {
                    data: kuluu_snapshot::ConquestData {
                        ranks: response.ranks,
                        controls,
                        influence: response.influence,
                        points: response.points,
                        tally_days: response.tally_days,
                    },
                });
            }
        }
        s2c::ROE_ACTIVELOG => {
            if let Ok(log) = decode::RoeActiveLog::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::RoeActiveLogReceived {
                    log: roe_active_log(&log),
                });
            }
        }
        s2c::CURRENCIES_1 | s2c::CURRENCIES_2 => {
            let page = if sub.opcode == s2c::CURRENCIES_2 {
                2
            } else {
                1
            };
            let _ = event_tx.send(AgentEvent::CurrenciesUpdated {
                page,
                body: sub.data.to_vec(),
            });
        }
        s2c::CLISTATUS2 => {
            if let Ok(cs) =
                decode::CliStatus2::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::SkillsUpdated {
                    skill_base: cs.skill_base.to_vec(),
                });
            }
        }
        s2c::EVENTUCOFF => {
            handle_eventucoff(sub.data, pending_event_end, cutscene, event_tx);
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
        s2c::WEATHER => {
            if let Ok(w) = decode::WeatherPacket::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // The server picks the fade length per change, so paired weather trials
                // need it from the log to compare onset timing.
                tracing::info!(
                    weather_number = w.weather_number,
                    offset_time = w.offset_time,
                    "0x057 weather change"
                );
                let _ = event_tx.send(AgentEvent::WeatherUpdated {
                    weather_number: w.weather_number,
                    transition_minutes: w.offset_time,
                });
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
        s2c::MISCDATA => {
            if let Ok(Some(record)) = ffxi_proto::unity_info::RankingRecord::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::UnityRankingReceived { record });
            }
            if let Ok(Some(merit)) = ffxi_proto::progression::MeritBalances::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::MeritBalancesReceived { merit });
            }
            if let Ok(Some(points)) = ffxi_proto::progression::JobPointBalances::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::JobPointBalancesReceived {
                    points: Box::new(points),
                });
            }
            if let Ok(Some(misc)) = ffxi_proto::monstrosity::MonstrosityMisc::decode(sub.data) {
                let _ = event_tx.send(AgentEvent::MonstrosityMiscReceived {
                    misc: Box::new(misc),
                });
            }
            if self_char_id != 0 {
                if let Some(operands) = decode::MiscDataJobOperands::decode(sub.data) {
                    let _ = event_tx.send(AgentEvent::SelfJobSupplementReceived {
                        char_id: self_char_id,
                        operands: operands.words,
                    });
                }
            }
            if let Some((icons, expiries)) = decode_miscdata_status_icons(
                sub.data,
                vana_clock.now(std::time::Instant::now()),
                now_unix_secs(),
            ) {
                let _ = event_tx.send(AgentEvent::StatusIconsUpdated { icons, expiries });
            }
        }
        // Treasure pool: 0x0D2 places an item (and/or gil) in a slot, 0x0D3
        // reports a lot, a win, or a loss against one.
        s2c::TROPHY_LIST => treasure::handle_trophy_list(
            sub.data,
            event_tx,
            sysmes,
            pool,
            name_cache,
            self_char_name,
        ),
        s2c::TROPHY_SOLUTION => {
            treasure::handle_trophy_solution(sub.data, event_tx, sysmes, pool, self_char_name)
        }
        s2c::ABIL_RECAST => {
            let recasts = decode_abil_recast(sub.data);
            let _ = event_tx.send(AgentEvent::AbilityRecastsUpdated { recasts });
            if self_char_id != 0 && decode::AbilRecast::is_complete_source(sub.data) {
                let _ = event_tx.send(AgentEvent::SelfAbilityRecastsReceived {
                    char_id: self_char_id,
                });
            }
        }
        // Wide-scan (tracking): the server frames a list with 0x0F6 ListStart, a
        // run of 0x0F4 entries, then 0x0F6 ListEnd; 0x0F5 streams the tracked
        // entity's position (vendor/server/src/map/packets/s2c/0x0f4..0x0f6*).
        s2c::TRACKING_STATE => {
            if let Ok(st) = decode::WidescanState::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if st.list_start {
                    let _ = event_tx.send(AgentEvent::WidescanListStart);
                }
                if st.list_end {
                    let _ = event_tx.send(AgentEvent::WidescanListEnd);
                }
            }
        }
        s2c::TRACKING_LIST => {
            if let Ok(e) = decode::WidescanEntry::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let mut entry = crate::state::WidescanEntry::from(e);
                // Retail resolves npc/mob wide-scan names client-side from the
                // ActIndex; sName only overrides (research/XiPackets
                // world/server/0x00F4). Servers send sName empty, so name the
                // entry from the zone's NPC-name DAT.
                if entry.name.is_empty() && entry.kind != ffxi_proto::map::tracking::kind::CHAR {
                    if let Some(name) = npc_name_resolver
                        .lookup(ffxi_dat::compose_id(*current_zone_id, entry.act_index))
                    {
                        entry.name = name.to_string();
                    }
                }
                entry.name = entity_display_name(&entry.name);
                let _ = event_tx.send(AgentEvent::WidescanEntryReceived { entry });
            }
        }
        s2c::TRACKING_POS => {
            if let Ok(p) = decode::WidescanPos::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::WidescanTrackUpdated {
                    tracked: (!p.lost).then(|| crate::state::WidescanPos::from(p)),
                });
            }
        }
        s2c::SCENARIO_ITEM => {
            if let Ok(ki) = decode::ScenarioItem::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if let Some(table) = mog.key_item_tables.get_mut(ki.table_index as usize) {
                    *table = KeyItemTableFlags {
                        received: true,
                        get_flags: ki.get_flags,
                        look_flags: ki.look_flags,
                    };
                }
                let _ = event_tx.send(AgentEvent::KeyItemsUpdated {
                    table_index: ki.table_index,
                    ids: ki.owned_key_item_ids(),
                    seen_ids: ki.seen_key_item_ids(),
                });
            }
        }
        s2c::EVENT | s2c::EVENTSTR | s2c::EVENTNUM => {
            if let Some(trigger) = named_event_trigger(sub, name_cache, npc_name_resolver) {
                mog.zone_in_triggers.push(trigger);
            }
        }
        s2c::GROUP_SOLICIT_REQ => {
            if let Some(inviter) = decode_party_invitation(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::System,
                        sender: "<server>".into(),
                        text: format!("{inviter} invites you to join a party."),
                        server_ts: 0,
                        relation: None,
                    },
                });
                let _ = event_tx.send(AgentEvent::PartyInvitation {
                    from: Some(inviter),
                });
            }
        }
        s2c::MESSAGE => {
            if let Some(line) = decode_std_message_examine(sub.data, name_cache) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            } else if let Some(text) = std_message_party_text(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::System,
                        sender: "<server>".into(),
                        text: text.into(),
                        server_ts: 0,
                        relation: None,
                    },
                });
            } else if let Some(lines) = std_message_number(sub.data).and_then(|message_id| {
                // The reference printed messages 260 and 261 as the installed
                // system-table entries of the same number.
                let params = std_message_text_params(sub.data);
                let [para, para2] = params.numbers;
                let message = decode::SystemMessage {
                    para,
                    para2,
                    message_id,
                };
                sysmes.system_message_with_strings(&message, self_char_name, &params.strings)
            }) {
                for line in lines {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            } else {
                tracing::debug!(
                    message = ?std_message_number(sub.data),
                    "s2c 0x009 message without an installed entry"
                );
            }
        }
        s2c::COMBINE_ANS => {
            if let Ok(answer) = decode::CombineAnswer::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(?answer, "s2c 0x06F synthesis result");
                // The reference prints a success after the skill-up line that
                // follows it in the datagram; a failure keeps its order.
                let lines = sysmes.synthesis_lines(&answer);
                sysmes.route_synthesis_lines(synthesis::is_success(answer.result), lines, event_tx);
                let _ = event_tx.send(AgentEvent::SynthesisResultReceived {
                    result: answer.result,
                    grade: answer.grade,
                    count: answer.count,
                    item_no: answer.item_no,
                    crystal: answer.crystal,
                    materials: answer.materials,
                });
            }
        }
        s2c::COMBINE_INF => {
            if let Ok(info) = decode::CombineInfo::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(?info, "s2c 0x070 synthesis result of another player");
                for line in sysmes.observer_lines(&info) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        s2c::BAZAAR_SHOPPING => {
            if let Some(line) = decode_bazaar_shopping_line(sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::EQUIP_INSPECT => match decode::EquipInspect::decode(sub.data) {
            Ok(decode::EquipInspect::Equipment(eq)) => {
                let _ = event_tx.send(AgentEvent::CheckEquipReceived {
                    target_id: eq.unique_no,
                    act_index: eq.act_index,
                    items: eq.items.iter().map(|i| (i.equip_kind, i.item_no)).collect(),
                });
            }
            Ok(decode::EquipInspect::General(g)) => {
                let _ = event_tx.send(AgentEvent::CheckGeneralReceived {
                    target_id: g.unique_no,
                    act_index: g.act_index,
                    main_job: g.main_job,
                    sub_job: g.sub_job,
                    main_job_lv: g.main_job_lv,
                    sub_job_lv: g.sub_job_lv,
                    master_lv: g.master_lv,
                    linkshell: g.linkshell_name(),
                    linkshell_icon: (g.linkshell_item_no != 0).then(|| {
                        kuluu_snapshot::CheckLinkshellIcon {
                            item_id: g.linkshell_item_no,
                            rgb: g.linkshell_icon_rgb(),
                        }
                    }),
                });
            }
            Err(e) => {
                tracing::warn!(error = %e, body_len = sub.data.len(), "0x0C9 EQUIP_INSPECT decode failed");
            }
        },
        s2c::INSPECT_MESSAGE => match decode::InspectMessage::decode(sub.data) {
            Ok(m) => {
                tracing::debug!(name = %m.name, own = m.own, "s2c 0x0CA inspect message");
                // The server also sends the player's own message at zone
                // entry, and the reference prints no title line for it.
                if let Some(line) = (!m.own)
                    .then(|| sysmes.title_line(&m.name, m.title))
                    .flatten()
                {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
                let _ = event_tx.send(AgentEvent::CheckMessageReceived {
                    name: m.name,
                    message: m.message,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_LIST => match decode::BazaarListItem::decode(sub.data) {
            Ok(row) => {
                let _ = event_tx.send(AgentEvent::BazaarItemReceived {
                    index: row.index,
                    item_no: row.item_no,
                    quantity: row.quantity,
                    price: row.price,
                    tax_rate: row.tax_rate,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_BUY => match decode::BazaarBuy::decode(sub.data) {
            Ok(buy) => {
                let _ = event_tx.send(AgentEvent::BazaarBuyResult {
                    ok: buy.state == decode::BazaarBuyState::Ok,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_CLOSE => match decode::BazaarClose::decode(sub.data) {
            Ok(_) => {
                let _ = event_tx.send(AgentEvent::BazaarClosed);
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::BAZAAR_SELL => match decode::BazaarSell::decode(sub.data) {
            Ok(sell) => {
                let _ = event_tx.send(AgentEvent::BazaarSoldToOther {
                    buyer: sell.buyer,
                    index: sell.index,
                    quantity: sell.quantity,
                });
            }
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::CHAT => {
            if let Some((title, options)) = decode_custom_menu(sub.data, autotranslate_names) {
                // Retail renders a GMPROMPT/_CUSTOM_MENU as an interactive prompt,
                // not a chat line (the packet's speaker is the player entity).
                let dialog = crate::state::DialogState {
                    // A customMenu carries no speaker entity, so blank the header
                    // (otherwise npc_id 0 renders as `#00000000`).
                    npc_name: Some(String::new()),
                    prompt: Some(title),
                    choices: options,
                    custom_menu: true,
                    cancel_armed: true,
                    ..Default::default()
                };
                let _ = event_tx.send(AgentEvent::EventDialog { dialog });
            } else if let Some(line) = decode_chat_std(sub.data, autotranslate_names) {
                if sub
                    .data
                    .first()
                    .is_some_and(|kind| has_system_header(*kind))
                {
                    let _ = event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine::plain(line.channel, "", SYSTEM_MESSAGE_HEADER),
                    });
                }
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        0x012 | 0x014 | 0x016 => {
            if let Some(line) = crate::raw_text::raw_text_line(sub.opcode, sub.data) {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::SYSTEMMES => {
            if let Ok(m) = decode::SystemMessage::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                // The installed table is the authority; the vocabulary
                // table only covers a missing install.
                let lines = sysmes
                    .system_message(&m, self_char_name)
                    .unwrap_or_else(|| vec![build_system_message_line(m)]);
                let text = lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ");

                if m.message_id <= 4 {
                    tracing::info!(
                        msg_id = m.message_id,
                        text = %text,
                        "0x053 SYSTEMMES: server denied zone change",
                    );
                } else if m.message_id == 7 || m.message_id == 35 {
                    tracing::info!(
                        msg_id = m.message_id,
                        seconds = m.para,
                        text = %text,
                        "0x053 SYSTEMMES: leavegame countdown tick",
                    );

                    let _ = event_tx.send(AgentEvent::LogoutCountdown {
                        seconds_remaining: m.para.min(u16::MAX as u32) as u16,
                        shutdown: m.message_id == 35,
                    });
                } else {
                    tracing::trace!(
                        msg_id = m.message_id,
                        para = m.para,
                        para2 = m.para2,
                        text = %text,
                        "0x053 SYSTEMMES",
                    );
                }
                for line in lines {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
        }
        s2c::GROUP_TBL => {
            if let Ok(tbl) =
                decode::GroupTbl::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    kind = ?tbl.kind,
                    member_count = tbl.members.len(),
                    zones = ?tbl.members.iter().map(|m| (m.unique_no, m.zone_no)).collect::<Vec<_>>(),
                    "0x0C8 GROUP_TBL (party definition)",
                );
                chat_receipts
                    .party_mut()
                    .replace(tbl.members.iter().map(|m| m.unique_no));
                let _ = event_tx.send(AgentEvent::PartyTableReset {
                    members: tbl.members,
                });
            }
        }
        s2c::GROUP_CHECKID => {
            if let Ok(id) = decode::GroupCheckId::decode(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(group_id = id.group_id, "0x0E1 GROUP_CHECKID (party id)");
                let _ = event_tx.send(AgentEvent::PartyGroupId {
                    group_id: id.group_id,
                });
            }
        }
        s2c::BALLISTA => match decode::BallistaPacket::decode(sub.data) {
            Ok(Some(decode::BallistaPacket::Scout(scout))) => {
                let player = (*self_pos_seeded).then_some((self_pos.pos.x, self_pos.pos.y));
                if let Some(line) = sysmes.ballista_line(&scout, player) {
                    let _ = event_tx.send(AgentEvent::ChatLine { line });
                }
            }
            Ok(Some(other)) => tracing::debug!(?other, "0x0E6 BALLISTA (stored by the HUD Bead)"),
            Ok(None) => {}
            Err(e) => warn_decode_err(sub.opcode, &e),
        },
        s2c::GROUP_LIST => {
            if let Ok((attrs, extra)) = decode::PartyAttrs::decode_group_list(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    id = attrs.unique_no,
                    is_self = attrs.unique_no == self_char_id,
                    hp = attrs.hp,
                    zone_no = attrs.zone_no,
                    "0x0DD GROUP_LIST",
                );
                chat_receipts.party_mut().insert(attrs.unique_no);
                let _ = event_tx.send(AgentEvent::PartyMemberUpdated {
                    member: party_member_from_attrs(&attrs, Some(&extra)),
                });
            }
        }
        s2c::GROUP_ATTR => {
            if let Ok(attrs) = decode::PartyAttrs::decode_group_attr(sub.data)
                .inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                tracing::info!(
                    id = attrs.unique_no,
                    is_self = attrs.unique_no == self_char_id,
                    hp = attrs.hp,
                    hpp = attrs.hpp,
                    zone_no = attrs.zone_no,
                    moghouse_flg = attrs.moghouse_flg,
                    "0x0DF GROUP_ATTR",
                );
                chat_receipts.party_mut().insert(attrs.unique_no);
                let _ = event_tx.send(AgentEvent::PartyMemberUpdated {
                    member: party_member_from_attrs(&attrs, None),
                });
            }
        }
        s2c::ITEM_MAX => {
            if let Ok(m) =
                decode::ItemMax::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let summary: Vec<String> = m
                    .capacities
                    .iter()
                    .enumerate()
                    .filter(|(_, &c)| c != 0)
                    .map(|(i, c)| format!("c{}={}", i, c))
                    .collect();
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!("Bag capacities: {}", summary.join(", ")),
                        server_ts: 0,
                        relation: None,
                    },
                });
                let _ = event_tx.send(AgentEvent::StorageAccessUpdated {
                    facts: kuluu_snapshot::StorageAccessFacts {
                        legacy_display_capacities: m.legacy_display_capacities.to_vec(),
                        satchel_selectable: m.satchel_selectable,
                        locker_access: m.locker_access,
                    },
                });
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: 0,
                    update: InventoryUpdate::Capacities {
                        capacities: m.capacities.to_vec(),
                    },
                });
            }
        }
        s2c::ITEM_SAME => {
            if let Ok(s) =
                decode::ItemSame::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                if matches!(s.state, decode::ItemSameState::AllLoaded) {
                    let _ = event_tx.send(AgentEvent::InventoryReady);
                }
            }
        }
        s2c::ITEM_NUM => {
            if let Ok(n) =
                decode::ItemNum::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!(
                            "📦 Qty: cat={} slot={} qty→{}{}",
                            n.category,
                            n.index,
                            n.quantity,
                            if n.lock_flg != 0 { " [locked]" } else { "" },
                        ),
                        server_ts: 0,
                        relation: None,
                    },
                });
                if n.quantity == 0 {
                    mog.hold(n.category, n.index, 0);
                }
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: n.category,
                    update: InventoryUpdate::QuantityChanged {
                        index: n.index,
                        quantity: n.quantity,
                        locked: n.lock_flg != 0,
                    },
                });
            }
        }
        s2c::ITEM_LIST => {
            if let Ok(l) =
                decode::ItemList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!(
                            "📦 Slot: cat={} slot={} item=#{} qty={}",
                            l.category, l.index, l.item_no, l.quantity,
                        ),
                        server_ts: 0,
                        relation: None,
                    },
                });
                mog.hold(l.category, l.index, l.item_no);
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: l.category,
                    update: InventoryUpdate::SlotChanged {
                        slot: ItemSlot {
                            index: l.index,
                            item_no: l.item_no,
                            quantity: l.quantity,
                            locked: l.lock_flg != 0,
                            unselectable: slot_unselectable(l.lock_flg),

                            price: 0,
                            charges_remaining: None,
                            next_use_vana_ts: None,
                            use_delay_end_vana_ts: None,
                            ready: None,
                        },
                    },
                });
            }
        }
        s2c::ITEM_ATTR => {
            if let Ok(a) =
                decode::ItemAttr::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let price_tag = if a.price != 0 {
                    format!(" price={}", a.price)
                } else {
                    String::new()
                };
                let _ = event_tx.send(AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::Debug,
                        sender: "client".into(),
                        text: format!(
                            "📦 Attr: cat={} slot={} item=#{} qty={}{}",
                            a.category, a.index, a.item_no, a.quantity, price_tag,
                        ),
                        server_ts: 0,
                        relation: None,
                    },
                });
                mog.hold(a.category, a.index, a.item_no);
                let ci = a.charge_info();
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: a.category,
                    update: InventoryUpdate::SlotChanged {
                        slot: ItemSlot {
                            index: a.index,
                            item_no: a.item_no,
                            quantity: a.quantity,
                            locked: a.lock_flg != 0,
                            unselectable: slot_unselectable(a.lock_flg),
                            price: a.price,
                            charges_remaining: ci.map(|c| c.charges),
                            next_use_vana_ts: ci.map(|c| c.next_use_vana_ts),
                            use_delay_end_vana_ts: ci.map(|c| c.use_delay_end_vana_ts),
                            ready: ci.map(|c| c.ready),
                        },
                    },
                });
                let _ = event_tx.send(AgentEvent::InventoryUpdated {
                    container: a.category,
                    update: InventoryUpdate::EquipmentDetailChanged {
                        index: a.index,
                        item_no: a.item_no,
                        words: decode::AugmentExtdata::decode(&a.extdata).map(|x| x.words),
                        escutcheon: decode::EscutcheonExtdata::decode(a.item_no, &a.extdata).map(
                            |data| kuluu_snapshot::EscutcheonProgress {
                                hundredths: data.hundredths,
                                penalty: data.penalty,
                                objective: data.objective,
                            },
                        ),
                    },
                });
                if crate::furnishing::is_furnishing_item(a.item_no) {
                    let _ = event_tx.send(AgentEvent::InventoryUpdated {
                        container: a.category,
                        update: InventoryUpdate::FurnishingChanged {
                            index: a.index,
                            item_no: a.item_no,
                            placement: crate::furnishing::placement(&a),
                        },
                    });
                }
            }
        }
        s2c::ITEM_SEARCH_RESULT => {
            let item = sub
                .data
                .get(..4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .and_then(|id| u16::try_from(id).ok())
                .unwrap_or(0);
            for line in
                item_search_lines(sysmes, &mog.containers_holding(item), item, self_char_name)
            {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::EQUIP_CLEAR => {
            let _ = event_tx.send(AgentEvent::EquipCleared);
        }
        s2c::EQUIP_LIST => {
            if let Ok(e) =
                decode::EquipList::decode(sub.data).inspect_err(|e| warn_decode_err(sub.opcode, e))
            {
                let _ = event_tx.send(AgentEvent::EquipUpdated {
                    slot: e.equip_slot,
                    container: e.container,
                    container_index: e.container_index,
                });
            }
        }
        // Self's appearance channel: LSB skips the owning char in every
        // ENTITY_UPDATE/SPAWN broadcast (vendor/server/src/map/zone_entities.cpp
        // `CZoneEntities::UpdateEntityPacket`), so a player never receives a
        // 0x00D CHAR_PC about itself. 0x051 is what it gets instead — at zone-in
        // (packets/c2s/0x00a_login.cpp GP_CLI_COMMAND_LOGIN::process), on gameok (c2s/0x00c_gameok.cpp GP_CLI_COMMAND_GAMEOK::process)
        // and on every equip/lockstyle/head-toggle change
        // (entities/charentity.cpp CCharEntity::flushEquipChanges, c2s/0x053_lockstyle.cpp GP_CLI_COMMAND_LOCKSTYLE::process,
        // c2s/0x0dc_config.cpp GP_CLI_COMMAND_CONFIG::process).
        s2c::GRAP_LIST => match decode::LookData::decode_grap_list(sub.data) {
            Some(look) => {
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
        _ => {
            tracing::trace!(
                opcode = format!("0x{:03x}", sub.opcode),
                len = sub.data.len(),
                "unhandled sub-packet"
            );
        }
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
const EVENT_WALKAWAY_YALMS: f32 = 2.0;

const NAME_MISS_BODY_HEX_CAP: usize = 96;

/// Marker the auto-release chat line carries. The live event tests assert its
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

fn is_fresh_bundle(last_applied: Option<u16>, incoming: u16) -> bool {
    match last_applied {
        None => true,
        Some(prev) => incoming != prev && incoming.wrapping_sub(prev) < 0x8000,
    }
}

/// The one local warning the client publishes for each event trigger rejected
/// because another event is active. Live-observed baseline text (chat mode
/// 191, empty sender) in docs/event-overlap-live-observations.json.
const EVENT_OVERLAP_WARNING: &str = "Another event was called while current event was running.";

/// Route a server-initiated event into the event VM: display it when the VM
/// can drive it (EVENT_END goes out when the script ends), auto-release it
/// otherwise so the char never sticks server-side InEvent (which rejects
/// zonelines, logout, and ~100 other c2s until 0x05B lands).
#[allow(clippy::too_many_arguments)]
async fn begin_server_event(
    map: &mut MapClient,
    sub_seq: &mut u16,
    server_last_seq: u16,
    current_zone_id: u16,
    position: &mut Position,
    dialog_session: &mut crate::event_dialog::DialogSession,
    trigger: EventTrigger,
    event_tx: &EventSender,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    auto_event_end: &mut Vec<(u32, u16, u16, u32)>,
    name_cache: &std::collections::HashMap<u32, String>,
    target_cache: &std::collections::HashMap<u16, u32>,
) {
    let (zone_id, unique_no, act_index, event_id) = (
        trigger.event_zone,
        trigger.unique_no,
        trigger.act_index,
        trigger.event_id,
    );
    if dialog_session.active_end().is_none() {
        cutscene.prepare_actors(trigger.mode, dialog_session);
    }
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
                channel: ChatChannel::Other,
                sender: String::new(),
                text: EVENT_OVERLAP_WARNING.into(),
                server_ts: 0,
                relation: None,
            },
        });
        return;
    };
    let initial = event_transport::prepare_initial(
        dialog_session,
        (unique_no, act_index, event_id),
        current_zone_id,
        sub_seq,
        position,
        event_tx,
    );
    if let Err(error) = initial
        .send(map, server_last_seq, dialog_session, pending_event_end)
        .await
    {
        tracing::warn!(%error, event_id, "initial event action submission failed");
        dialog_session.clear();
        cutscene.end(crate::event_dialog::EventSessionExit::Cancelled, event_tx);
        auto_event_end.push((
            unique_no,
            act_index,
            event_id,
            ffxi_event::EVENT_CANCELLED_END_PARA,
        ));
        let _ = event_tx.send(AgentEvent::Error {
            message: error.to_string(),
        });
        return;
    }
    let cues = dialog_session.take_cues();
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
        for cue in cues {
            cutscene.push(cue, event_tx);
        }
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
            let _ = event_tx.send(AgentEvent::ChatLine {
                line: ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::System,
                    sender: "client".into(),
                    text: match stopped_op {
                        Some(op) => format!(
                            "[event] cutscene {event_id} {EVENT_AUTO_SKIPPED_MARKER} (unimplemented opcode 0x{op:02X})"
                        ),
                        None => format!(
                            "[event] cutscene {event_id} {EVENT_AUTO_SKIPPED_MARKER} ({})",
                            reason.as_str()
                        ),
                    },
                    server_ts: 0,
                    relation: None,
                },
            });
            // The error line the player sees: the auto-skip system line above
            // is the operator's marker, this is the cancel reason.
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
    }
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
fn datagram_header_id(next_sub_sync: u16) -> u16 {
    next_sub_sync.wrapping_sub(1)
}

/// Reactor-local model of the self player's in-flight action (see
/// `keepalive_loop`). `bar` is Some only for spells; instant JA/WS/ranged set
/// only the `lock_until` re-issue gate.
struct CastInFlight {
    lock_until: std::time::Instant,
    bar: Option<CastBar>,
}

/// Armed at send but not started: the bar waits for the server's own
/// BATTLE2 MagicStart so it cannot lead the cast pose and the "starts casting"
/// line by a round trip.
struct CastBar {
    name: String,
    total_ms: u32,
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
                    end(false);
                    clear = true;
                }
                _ => {}
            }
        }
    }
    if clear {
        *cast_in_flight = None;
    }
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

#[allow(clippy::too_many_arguments)]
async fn keepalive_loop(
    map: &mut MapClient,
    mut sub_seq: u16,
    mut server_last_seq: u16,
    mut pending_event_end: Vec<(u32, u16, u16)>,
    // 0x076 GROUP_LIST_REQ was skipped at zone-in because we were InEvent;
    // fire it on the first tick after the event clears.
    mut group_list_deferred: bool,
    // No zone-in datagram arrived before the bootstrap would have sent GAMEOK,
    // 0x076 and 0x061; send them after the first fresh datagram.
    mut zone_in_requests_deferred: bool,
    // A zone hop: the reference sends no 0x076 and the server pushes the roster.
    zone_hop: bool,
    mut cutscene: crate::event_dialog::CutsceneScope,
    self_char_id: u32,
    character_name: String,
    mut current_zone_id: u16,
    mut self_act_index: Option<u16>,
    cmd_rx: &mut mpsc::Receiver<AgentCommand>,
    event_tx: EventSender,
    event_end: EventEndPolicy,
    mut name_cache: std::collections::HashMap<u32, String>,
    mut target_cache: std::collections::HashMap<u16, u32>,
    mut kind_cache: std::collections::HashMap<u32, CachedEntityKind>,
    mut claim_cache: std::collections::HashMap<u32, u32>,
    mut name_miss_dedup: std::collections::HashMap<
        (u32, crate::state::NameMissKind),
        std::time::Instant,
    >,
    mut self_pos: Position,

    mut self_pos_seeded: bool,
    mut enterzone_seen: bool,
    // Published once the self position seed lands, when the bootstrap ended
    // without it.
    mut pending_in_zone: Option<InZoneAnnouncement>,
    mut npc_name_resolver: NpcNameResolver,
    mut emote_text_resolver: EmoteTextResolver,
    autotranslate_names: ffxi_dat::autotranslate_names::InstalledNames,
    mut sysmes_resolver: treasure::SysMesResolver,
    mut mes_basic_resolver: MesBasicResolver,
    mut treasure_pool: treasure::TreasurePool,
    mut mog: SelfMogState,
    flood_zone_messages: Vec<(u16, Vec<u8>)>,
    spell_table: Option<std::sync::Arc<ffxi_dat::spell_info::SpellTable>>,
    mut spell_recasts: ReceivedSpellRecasts,
    // The search server listens beside the auth/lobby ports on
    // session::Config::server, not on the per-zone map address.
    search_endpoint: crate::search_client::SearchEndpoint,
    pending_key_items_seen: &mut key_items::PendingKeyItemsSeen,
    chat_receipts: &mut ChatReceiptScope,
    mut blue_magic_receipts: BlueMagicReceiptScope,
    mut vana_clock: ServerVanaClock,
    // The config word the zone-in drain left (see `track_config_word`).
    mut config_flags: u32,
    // The own race the zone-in drain left (see `track_self_race`).
    mut self_race: Option<u8>,
    // The reference shows the server message in the chat log after login
    // (artifacts/nameplate-size-20261110/reference-v30-mh). Its behaviour
    // after a zone change is not observed, so only the login zone asks.
    request_server_message: bool,
) -> Result<MapOutcome> {
    let mut last_recv = std::time::Instant::now();

    // ITEM_STACK is rate-limited server-side: a second sort of the same container
    // within 1s trips LSB's lightluggage counter and can force-logout the char
    // (vendor/server/src/map/packets/c2s/0x03a_item_stack.cpp GP_CLI_COMMAND_ITEM_STACK::process). Throttle here
    // so mashing the Sort key can never reach that.
    let mut last_item_stack: std::collections::HashMap<u8, std::time::Instant> =
        std::collections::HashMap::new();

    let mut net_health = crate::net_health::NetHealth::new();
    let mut last_net_emit = std::time::Instant::now();
    let mut keepalive_send_failing = false;

    let mut zone_transition_sent = false;
    // A viewer's report that the zone finished streaming. Until it arrives, a player-driven
    // session holds the zone-in cutscene; `zone_in_hold_since` times the backstop.
    let mut zone_arrival_ready = false;
    let mut zone_in_hold_since: Option<std::time::Instant> = None;

    // One warn per pinned event when the player moves while it is held.
    let mut walk_warning_sent = false;

    let mut resrdy_sent = false;

    let mut server_seq_applied: Option<u16> = None;

    let mut tick = tokio::time::interval(SESSION_TICK_PERIOD);
    tick.tick().await;
    let mut last_tick_at: Option<std::time::Instant> = None;
    let mut event_tick = tokio::time::interval(EVENT_TICK_PERIOD);
    let mut reconnect_addr: Option<std::net::SocketAddr> = None;

    let mut reconnect_via_zoneline: Option<u32> = None;
    let mut terminal_disconnect = false;
    // The kind of the last 0x0E7 REQLOGOUT the client sent: retail's /shutdown
    // must return to the login/server-select screen while /logout returns to the
    // character list, so the terminal 0x00B LOGOUT reason carries which one was
    // requested (issue #156). A server-initiated logout (no client request) keeps
    // the logout flavor.
    // vendor/server/src/map/packets/c2s/0x0e7_reqlogout.cpp
    let mut last_reqlogout_shutdown = false;

    let mut pending_maprect: Option<(std::time::Instant, u32)> = None;
    let mut event_actor_load: Option<EventActorLoad> = None;

    let mut pending_event_end_since: Option<std::time::Instant> = None;
    let mut pending_event_end_anchor: Option<Vec3> = None;

    // Events the VM produced no frame for (frameless completion, unimplemented
    // opcode, missing DAT): EVENT_END goes out on the next send tick so the
    // server doesn't hold the character InEvent behind an empty dialog.
    // (unique_no, act_index, event_id, end_para).
    let mut auto_event_end: Vec<(u32, u16, u16, u32)> = Vec::new();

    let mut dialog_session = crate::event_dialog::DialogSession::new(
        npc_name_resolver.root.clone(),
        character_name.clone(),
    );
    if let Some(race) = self_race {
        dialog_session.set_player_race(race);
    }
    if let Some((game_time, at)) = vana_clock.anchor {
        dialog_session.sync_game_clock(ffxi_event::vm::ClientGameClock::synced(game_time, at));
    }

    for (opcode, body) in &flood_zone_messages {
        emit_zone_message_chat(
            *opcode,
            body,
            &mut dialog_session,
            current_zone_id,
            &name_cache,
            &event_tx,
        );
    }

    let mut local_menu = crate::local_menu::LocalMenuSession::new();

    let mut dbox = crate::delivery_box::DeliveryBoxSession::default();

    let mut auction = crate::auction::AuctionFlow::default();
    let ah_search_inflight = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

    // Delivery-box recipient entry: `awaiting_recipient` is set while the
    // name-entry frame is up (the next TextInput answers it);
    // `recipient_lookup` serializes 0x04D Queries so each PBX_RESULT
    // RecipientCheck settles only the name it answers (kuluu-next-2b4).
    let mut awaiting_recipient = false;
    // The reply to an event script's text-input window, held for the
    // `EndEventChoice` below that carries it into the event VM.
    let mut event_text_reply: Option<String> = None;
    let mut recipient_lookup = crate::delivery_box::RecipientLookup::default();
    // The recipient locked by a successful Query; the session injects it into
    // outgoing `Set` so the dedicated screen (and relay) never re-send it.
    let mut locked_recipient: Option<String> = None;

    // LOC_INVENTORY mirror for the delivery-box item picker:
    // slot -> (item_no, quantity, locked). Maintained inline from
    // ITEM_LIST/ITEM_ATTR/ITEM_NUM before they reach handle_sub_packet.
    let mut inv_mirror: std::collections::BTreeMap<u8, (u16, u32, bool)> =
        std::collections::BTreeMap::new();

    let mut is_healing = false;

    let mut search_comment: [String; 3] = Default::default();
    // The comment as last sent. The reference sent an unchanged comment
    // again only while it was empty.
    let mut search_comment_sent: Option<[String; 3]> = None;
    let mut inbound_injection = crate::inbound_injection::InboundInjection::from_env();
    let session_started_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as u32);

    let mut last_keepalive_pos: Vec3 = self_pos.pos;

    let mut last_move_emission: Option<std::time::Instant> = None;
    let mut send_cadence = send_cadence::SendCadence::default();
    let mut last_emitted_pos: Vec3 = self_pos.pos;

    let mut cursor_target_index = 0;

    let mut rubber_band_target: Option<Vec3> = None;
    let mut last_rubber_band_step: std::time::Instant = std::time::Instant::now();

    let zone_in_settle_until = std::time::Instant::now() + ZONE_IN_SETTLE;

    let mut self_in_mog_house = false;

    // In-flight self action: gates re-issuing another action until `lock_until`,
    // and (for spells) drives the cast bar via Self Cast* events. Optimistic on
    // send; cleared by the timer, by movement (spell interrupt), or on a fresh
    // action. See ActionKind::{cast_bar, action_lock_ms}.
    let mut cast_in_flight: Option<CastInFlight> = None;

    let mut shop_session = ShopSession::default();

    let mut server_message = crate::server_message::ServerMessageFetch::default();
    // Sent with the zone-in requests; a deferred zone-in defers it too.
    let mut server_message_request_pending = request_server_message;
    if server_message_request_pending && !zone_in_requests_deferred {
        server_message_request_pending = false;
        let payload = build_subpacket_server_message_request(sub_seq, 0, 0);
        sub_seq = sub_seq.wrapping_add(1);
        if let Err(e) = map
            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
            .await
        {
            tracing::warn!(error = %e, "server message request send failed");
        }
    }

    loop {
        tokio::select! {
            cmd = cmd_rx.recv() => {
                if let Some(c) = cmd.as_ref() {
                    tracing::debug!(variant = ?std::mem::discriminant(c), "cmd_rx recv");
                }
                // An open event text-input window takes the reply before the
                // recipient prompt and the other text consumers see it.
                let cmd = match cmd {
                    Some(AgentCommand::TextInput { text }) if !awaiting_recipient => {
                        match dialog_session.text_input_target() {
                            Some((event_id, act_index, event_num)) => {
                                event_text_reply = Some(text);
                                Some(AgentCommand::EndEventChoice {
                                    event_id,
                                    act_index,
                                    event_num,
                                    choice: 0,
                                })
                            }
                            None => Some(AgentCommand::TextInput { text }),
                        }
                    }
                    other => other,
                };
                match cmd {
                    None => break,
                    // Direct session callers bypass the reactor's boundary check.
                    Some(c) if c.non_finite_field().is_some() => {
                        let field = c.non_finite_field().unwrap_or_default();
                        let _ = event_tx.send(crate::reactor::non_finite_rejection(field));
                    }
                    Some(AgentCommand::GroundCorrection { zone_id, self_id, x, y, z, .. }) => {
                        if zone_id == current_zone_id
                            && self_id == self_char_id
                            && crate::state::apply_ground_height_correction(&mut self_pos, x, y, z)
                        {
                            let _ = event_tx.send(AgentEvent::PositionChanged { pos: self_pos });
                        }
                    }
                    Some(AgentCommand::InjectInbound { hex }) => {
                        match inbound_injection.queue_hex(&hex) {
                            Ok(opcodes) => tracing::info!(
                                target: "inbound_injection",
                                ?opcodes,
                                "queued inbound subpackets"
                            ),
                            Err(message) => {
                                let _ = event_tx.send(AgentEvent::Error { message });
                            }
                        }
                    }
                    Some(AgentCommand::SetCursorTarget { zone_id, target_index }) => {
                        if zone_id == current_zone_id {
                            cursor_target_index = face_target_for(target_index, self_act_index);
                        }
                    }
                    Some(AgentCommand::Move { x, y, z, heading }) => {
                        // Translation (not a turn-in-place) interrupts a spell in
                        // flight — retail cancels the cast when the caster moves.
                        // Instant JA/WS/ranged locks are unaffected.
                        let moved = (x - self_pos.pos.x).abs() > f32::EPSILON
                            || (y - self_pos.pos.y).abs() > f32::EPSILON
                            || (z - self_pos.pos.z).abs() > f32::EPSILON;
                        self_pos = Position { pos: Vec3 { x, y, z }, heading, ..self_pos };
                        let _ = event_tx.send(AgentEvent::PositionChanged { pos: self_pos });
                        if moved {
                            if let Some(c) = &cast_in_flight {
                                if let Some(bar) = &c.bar {
                                    if bar.started_at.is_some() {
                                        let _ = event_tx
                                            .send(AgentEvent::SelfCastEnded { interrupted: true });
                                    }
                                    cast_in_flight = None;
                                }
                            }
                        }
                    }
                     Some(AgentCommand::StopMove) => {  }
                     Some(AgentCommand::SetFps { max }) => {
                         let _ = event_tx.send(AgentEvent::SetFps { max });
                     }
                     Some(AgentCommand::EndEventBack) if local_menu.active() => {
                        match local_menu.back() {
                            crate::local_menu::Back::Frame(dialog) => {
                                let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                            }
                            crate::local_menu::Back::LayoutLeft(dialog) => {
                                let payload = build_subpacket_layout_end(sub_seq);
                                sub_seq = sub_seq.wrapping_add(1);
                                if let Err(e) = map
                                    .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                    .await
                                {
                                    tracing::warn!(error = %e, "layout end send failed");
                                }
                                let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                            }
                            crate::local_menu::Back::Close => {
                                local_menu.clear();
                                let _ = event_tx.send(AgentEvent::EventEnded);
                            }
                        }
                    }
                     Some(command @ (AgentCommand::EndEvent | AgentCommand::EndEventBack)) => {
                        // Local menus first: dismissing one never involves the server.
                        if local_menu.active() {
                            local_menu.clear();
                            let _ = event_tx.send(AgentEvent::EventEnded);
                        // VM-driven event: cancel — the VM reports the frame's
                        // cancel result and EVENT_END carries the cancel
                        // EndPara; the server script decides what it means
                        // (OnEventFinish result, vendor/server/src/map/packets/
                        // c2s/0x05b_eventend.cpp GP_CLI_COMMAND_EVENTEND::process).
                        } else if let Some(step) = event_transport::prepare(
                                &mut dialog_session, if matches!(command, AgentCommand::EndEventBack) {
                                    event_transport::Drive::BackCancel
                                } else { event_transport::Drive::Cancel }, current_zone_id,
                                &pending_event_end, &mut sub_seq, &mut self_pos, &event_tx,
                            ) {
                            let (advance, cues, dialogs) = step
                                .send(map, server_last_seq, &mut dialog_session, &mut pending_event_end)
                                .await?;
                            for cue in cues {
                                cutscene.push(cue, &event_tx);
                            }
                            publish_event_dialogs(dialogs, &event_tx, &cutscene, &target_cache, &name_cache, dialog_session.item_wording());
                            if dialog_session.take_frame_closed() {
                                let _ = event_tx.send(AgentEvent::DialogDismissed);
                            }
                            match advance {
                                crate::event_dialog::Advance::Frame(mut dialog) => {
                                    attribute_event_speaker(&mut dialog, &cutscene, &target_cache, &name_cache);
                                    emit_event_speech_to_chat(&event_tx, &dialog, dialog_session.item_wording());
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
                                }
                                crate::event_dialog::Advance::Ended { error, .. } => {
                                    if let Some(line) = error {
                                        let _ = event_tx.send(AgentEvent::Error { message: line });
                                    }
                                    cutscene.end(crate::event_dialog::EventSessionExit::Cancelled, &event_tx);
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                }
                                // Esc mid-wait: the VM defers the cancel to the
                                // next message wait; if none follows, the scene
                                // just plays out (kuluu-bxts: cancel latch).
                                crate::event_dialog::Advance::Waiting => {}
                            }
                        } else if !pending_event_end.is_empty() {
                            let mut payload = Vec::new();
                            for (unique_no, act_index, event_num) in pending_event_end.drain(..) {
                                payload.extend(build_subpacket_event_end(sub_seq, unique_no, act_index, current_zone_id, event_num, 0, ffxi_proto::map::c2s::event_end_mode::END));
                                sub_seq = sub_seq.wrapping_add(1);
                            }
                            if let Err(e) = map.send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq).await {
                                tracing::warn!(error = %e, "EVENT_END send failed");
                            }
                            cutscene.end(crate::event_dialog::EventSessionExit::ScriptEnded, &event_tx);
                            let _ = event_tx.send(AgentEvent::EventEnded);
                        } else {
                            // Nothing outstanding server-side: every tracked
                            // event lives in dialog_session or
                            // pending_event_end, and LSB drops a 0x05B whose
                            // EventPara doesn't match currentEvent->eventId
                            // (vendor/server/src/map/packets/c2s/
                            // validation.cpp PacketValidator::isInEvent), so there is no valid
                            // event-finish to fabricate here.
                            cutscene.end(crate::event_dialog::EventSessionExit::ScriptEnded, &event_tx);
                            let _ = event_tx.send(AgentEvent::EventEnded);
                        }
                    }
                    Some(AgentCommand::EndEventChoice {
                        event_id,
                        act_index,
                        event_num,
                        choice,
                    }) => {
                        let text_reply = event_text_reply.take();
                        // Local menus consume choices before the event VM.
                        if local_menu.active() {
                            match local_menu.advance(Some(choice)) {
                                crate::local_menu::Advance::Frame(dialog) => {
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                                }
                                crate::local_menu::Advance::HouseOpen { open, frame } => {
                                    let payload = build_subpacket_house_open(sub_seq, open);
                                    sub_seq = sub_seq.wrapping_add(1);
                                    if let Err(e) = map
                                        .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                        .await
                                    {
                                        tracing::warn!(error = %e, open, "house open send failed");
                                    } else {
                                        mog.house_open = open;
                                    }
                                    let _ = event_tx
                                        .send(AgentEvent::EventDialog { dialog: frame });
                                }
                                crate::local_menu::Advance::LayoutEntered { frame } => {
                                    let _ = event_tx.send(AgentEvent::ChatLine {
                                        line: ChatLine {
                                            spans: Vec::new(),
                                            channel: ChatChannel::GameMessage {
                                                log_mode: Some(LAYOUT_LINE_LOG_MODE),
                                            },
                                            sender: String::new(),
                                            text: crate::local_menu::LAYOUT_MOOGLE_LINE.into(),
                                            server_ts: 0,
                                            relation: None,
                                        },
                                    });
                                    let _ = event_tx
                                        .send(AgentEvent::EventDialog { dialog: frame });
                                }
                                crate::local_menu::Advance::LayoutLeft { frame } => {
                                    let payload = build_subpacket_layout_end(sub_seq);
                                    sub_seq = sub_seq.wrapping_add(1);
                                    if let Err(e) = map
                                        .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                        .await
                                    {
                                        tracing::warn!(error = %e, "layout end send failed");
                                    }
                                    let _ = event_tx
                                        .send(AgentEvent::EventDialog { dialog: frame });
                                }
                                crate::local_menu::Advance::Stub { notice, frame } => {
                                    // The reference prints nothing for these rows.
                                    tracing::debug!(%notice, "mog menu stub row");
                                    let _ = event_tx
                                        .send(AgentEvent::EventDialog { dialog: frame });
                                }
                                crate::local_menu::Advance::Exit(kind) => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                    send_mog_house_exit(
                                        map,
                                        kind,
                                        self_pos,
                                        self_act_index,
                                        &mut sub_seq,
                                        server_last_seq,
                                        &mut pending_maprect,
                                        &event_tx,
                                    )
                                    .await;
                                }
                                crate::local_menu::Advance::ChangeJob { main_job, sub_job } => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                    send_myroom_job(
                                        map,
                                        main_job,
                                        sub_job,
                                        &mut sub_seq,
                                        server_last_seq,
                                        &event_tx,
                                    )
                                    .await;
                                }
                                // Storage bags are browsed client-side (the server
                                // already streamed every container); the native
                                // viewer opens its Storage list from the same choice.
                                crate::local_menu::Advance::OpenStorageList => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                }
                                crate::local_menu::Advance::DeliveryOpen { box_no } => {
                                    // The dedicated screen (gated on the snapshot's
                                    // delivery_box) takes the display; the menu
                                    // levels beneath it stay so PostClose lands back
                                    // on the Receive/Send submenu rather than the
                                    // world.
                                    local_menu.suspend();
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                    let op = dbox.request_open(box_no, false);
                                    send_pbx(map, &op, &mut sub_seq, server_last_seq, &event_tx).await;
                                }
                                crate::local_menu::Advance::DeliveryTake { box_no: _, slot } => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                    match dbox.request_take(slot, std::time::Instant::now()) {
                                        Some(op) => {
                                send_pbx(map, &op, &mut sub_seq, server_last_seq, &event_tx).await;
                            }
                                        None => tracing::debug!(slot, "delivery take refused: another take is in flight"),
                                    }
                                }
                                crate::local_menu::Advance::Delivery { op } => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                    send_pbx(map, &op, &mut sub_seq, server_last_seq, &event_tx).await;
                                }
                                crate::local_menu::Advance::DeliveryRecipient { frame } => {
                                    // The next TextInput answers this frame.
                                    awaiting_recipient = true;
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog: frame });
                                }
                                crate::local_menu::Advance::DeliveryPut { slot } => {
                                    // Offer sendable LOC_INVENTORY stacks: skip Gil
                                    // (index 0), empty slots, equipped/locked gear,
                                    // and NoDelivery items without CanSendAccount
                                    // (dboxutils.cpp AddItemsToBeSent).
                                    let items: Vec<crate::local_menu::PickableItem> = inv_mirror
                                        .iter()
                                        .filter(|&(&inv_slot, &(item_no, quantity, locked))| {
                                            inv_slot != 0
                                                && item_no != 0
                                                && quantity != 0
                                                && !locked
                                                && ffxi_vocab::item_flags::deliverable(item_no)
                                        })
                                        .map(|(&inv_slot, &(item_no, quantity, _))| {
                                            crate::local_menu::PickableItem {
                                                inventory_slot: inv_slot,
                                                item_no,
                                                quantity,
                                            }
                                        })
                                        .collect();
                                    let dialog = local_menu.open_delivery_pick(slot, &items);
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                                }
                                crate::local_menu::Advance::Close => {
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                }
                            }
                        // VM-driven event: feed the selection to the script and
                        // advance; only send EVENT_END once it ends.
                        } else if let Some(step) = event_transport::prepare(
                                &mut dialog_session,
                                text_reply.map_or(event_transport::Drive::Choice(choice), event_transport::Drive::Text),
                                current_zone_id,
                                &pending_event_end, &mut sub_seq, &mut self_pos, &event_tx,
                            ) {
                            let (advance, cues, dialogs) = step
                                .send(map, server_last_seq, &mut dialog_session, &mut pending_event_end)
                                .await?;
                            for cue in cues {
                                cutscene.push(cue, &event_tx);
                            }
                            publish_event_dialogs(dialogs, &event_tx, &cutscene, &target_cache, &name_cache, dialog_session.item_wording());
                            if dialog_session.take_frame_closed() {
                                let _ = event_tx.send(AgentEvent::DialogDismissed);
                            }
                            match advance {
                                crate::event_dialog::Advance::Frame(mut dialog) => {
                                    attribute_event_speaker(&mut dialog, &cutscene, &target_cache, &name_cache);
                                    emit_event_speech_to_chat(&event_tx, &dialog, dialog_session.item_wording());
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
                                }
                                crate::event_dialog::Advance::Ended { error, .. } => {
                                    let stalled = error.is_some();
                                    if let Some(line) = error {
                                        let _ = event_tx.send(AgentEvent::Error { message: line });
                                    }
                                    cutscene.end(
                                        if stalled {
                                            crate::event_dialog::EventSessionExit::Cancelled
                                        } else {
                                            crate::event_dialog::EventSessionExit::ScriptEnded
                                        },
                                        &event_tx,
                                    );
                                    let _ = event_tx.send(AgentEvent::EventEnded);
                                }
                                crate::event_dialog::Advance::Waiting => {}
                            }
                        } else {
                            let payload = build_subpacket_event_end(
                                sub_seq,
                                event_id,
                                act_index,
                                current_zone_id,
                                event_num,
                                choice,
                                ffxi_proto::map::c2s::event_end_mode::END,
                            );
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                .await
                            {
                                tracing::warn!(error = %e, "EVENT_END (choice) send failed");
                            }

                            take_pending_event_end(&mut pending_event_end, event_id, event_num);
                            cutscene.end(crate::event_dialog::EventSessionExit::ScriptEnded, &event_tx);
                            let _ = event_tx.send(AgentEvent::EventEnded);
                        }
                    }
                    Some(AgentCommand::Disconnect) => {
                        let _ = event_tx.send(AgentEvent::Disconnected { reason: "agent requested disconnect".into() });
                        break;
                    }
                    Some(AgentCommand::ReqLogout { kind }) => {
                        last_reqlogout_shutdown = matches!(
                            kind,
                            crate::state::ReqLogoutKind::ShutdownToggle
                                | crate::state::ReqLogoutKind::ShutdownOn
                                | crate::state::ReqLogoutKind::ShutdownOff
                        );
                        let (mode, kind_wire) = kind.wire_pair();
                        let payload = build_subpacket_reqlogout(sub_seq, mode, kind_wire);
                        tracing::info!(
                            ?kind,
                            mode,
                            kind_wire,
                            sub_seq,
                            "reqlogout send (0x0E7)"
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "reqlogout send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("reqlogout send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::Snapshot) => {
                        let stage = if pending_in_zone.is_some() {
                            Stage::Zoning
                        } else {
                            Stage::InZone
                        };
                        let _ = event_tx.send(AgentEvent::Connected {
                            account_id: 0,
                            char_id: self_char_id,
                            character: character_name.clone(),
                            zone_id: current_zone_id,
                        });
                        let _ = event_tx.send(AgentEvent::StageChanged { stage });
                        let _ = event_tx.send(AgentEvent::PositionChanged { pos: self_pos });
                        let _ = event_tx.send(AgentEvent::Diagnostics {
                            diagnostics: Diagnostics {
                                stage: Some(stage),
                                blowfish_status: Some(BlowfishStatus::Accepted),
                                sync_in: Some(server_last_seq),
                                sync_out: Some(datagram_header_id(sub_seq)),
                                last_server_packet_age_ms: Some(last_recv.elapsed().as_millis() as u64),
                                cert_sha256: None,
                                map_server_addr: Some(map.server_addr().to_string()),
                            },
                        });
                    }
                    Some(AgentCommand::Chat { kind, text }) => {
                        if is_logout_start(&text) && in_event(&dialog_session, &pending_event_end) {
                            let _ = event_tx.send(AgentEvent::ChatLine {
                                line: ChatLine {
                                    spans: Vec::new(),
                                    channel: ChatChannel::System,
                                    sender: "<client>".into(),
                                    text: LOGOUT_REFUSED_IN_EVENT.into(),
                                    server_ts: 0,
                                    relation: None,
                                },
                            });
                            continue;
                        }
                        report_chat_truncation(&text, &event_tx);
                        let payload = build_subpacket_chat(sub_seq, kind, &text);
                        tracing::info!(
                            kind,
                            len = text.len(),
                            sub_seq,
                            payload_bytes = payload.len(),
                            "chat send (0x0B5)"
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "chat send failed");
                        }
                    }
                    Some(AgentCommand::Tell { to, text }) => {
                        report_chat_truncation(&text, &event_tx);
                        let payload = build_subpacket_tell(sub_seq, &to, &text);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "tell send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("tell send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::CustomMenuRespond { title, option }) => {
                        // The customMenu is fully client-driven: the server holds
                        // the context and only awaits the `_CUSTOM_MENU` tell, so
                        // clear the prompt locally rather than waiting for an event.
                        let text = custom_menu_reply(&character_name, &title, option.as_deref());
                        tracing::info!(sub_seq, reply = %text, "custom menu reply send (0x0B6)");
                        let payload = build_subpacket_tell(sub_seq, CUSTOM_MENU_SENDER, &text);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "custom menu reply send failed");
                        }
                        cutscene.end(crate::event_dialog::EventSessionExit::ScriptEnded, &event_tx);
                        let _ = event_tx.send(AgentEvent::EventEnded);
                    }
                    Some(AgentCommand::Action {
                        target_id,
                        target_index,
                        kind,
                    }) => {
                        if matches!(kind, crate::state::ActionKind::Talk) {
                            shop_session.last_talk_target = target_id;
                        }
                        // The MH exit door is client-synthesized (LSB spawns no door
                        // NPC) — never let an action on it reach the wire.
                        if target_id == crate::local_menu::MH_DOOR_ENTITY_ID {
                            if matches!(kind, crate::state::ActionKind::Talk)
                                && dialog_session.active_end().is_none()
                            {
                                if let Some(myroom) = mog.myroom {
                                    let dialog =
                                        local_menu.open_mh_exit(&myroom, mog.mh_2f_unlocked);
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                                }
                            }
                            continue;
                        }
                        // Retail client cast time comes from the spell DAT, not LSB.
                        let dat_cast_ms = match &kind {
                            crate::state::ActionKind::CastMagic { spell_id, .. } => spell_table
                                .as_ref()
                                .and_then(|t| t.lookup(*spell_id as u16))
                                .map(|s| s.cast_time_ms)
                                .filter(|ms| *ms > 0),
                            _ => None,
                        };
                        // Reject a fresh action while the previous one is still
                        // locked in (retail refuses the cast/ability rather than
                        // queueing it). Non-locking actions (Attack/Talk/…) pass.
                        if kind.action_lock_ms(dat_cast_ms).is_some() {
                            if let Some(c) = &cast_in_flight {
                                if std::time::Instant::now() < c.lock_until {
                                    let text = if matches!(
                                        kind,
                                        crate::state::ActionKind::CastMagic { .. }
                                    ) {
                                        "Unable to cast spells at this time."
                                    } else {
                                        "You must wait longer to perform that action."
                                    };
                                    let _ = event_tx.send(AgentEvent::ChatLine {
                                        line: ChatLine {
                                            spans: Vec::new(),
                                            channel: ChatChannel::System,
                                            sender: "<client>".into(),
                                            text: text.into(),
                                            server_ts: 0,
                                            relation: None,
                                        },
                                    });
                                    continue;
                                }
                            }
                        }
                        // Outgoing throttling does not publish Next. Received counters and local reset defaults retain separate provenance.
                        if let crate::state::ActionKind::CastMagic { spell_id, .. } = &kind {
                            spell_recasts.settle_outgoing(cast_in_flight.is_some());
                            if spell_recasts.blocks_send(*spell_id as u16, std::time::Instant::now()).is_some() {
                                let _ = event_tx.send(AgentEvent::ChatLine { line: ChatLine {
                                    spans: Vec::new(), channel: ChatChannel::System, sender: "<client>".into(),
                                    text: "Unable to cast spells at this time.".into(), server_ts: 0,
                                    relation: None,
                                }});
                                continue;
                            }
                        }
                        let payload = match build_subpacket_action(
                            sub_seq,
                            target_id,
                            target_index,
                            &kind,
                            in_event(&dialog_session, &pending_event_end),
                        ) {
                            Ok(payload) => payload,
                            Err(reason) => {
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("action not sent: {reason}"),
                                });
                                continue;
                            }
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "action send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("action send: {e}"),
                            });
                        } else {
                            log_action_sent(target_id, target_index, &kind);
                            if matches!(
                                kind,
                                crate::state::ActionKind::RaiseMenu { .. }
                                    | crate::state::ActionKind::TractorMenu { .. }
                            ) {
                                // LSB consumes the offer in c2s 0x01A without
                                // sending a matching 0x0F9 reset; the retail
                                // client closes the submenu immediately.
                                let _ = event_tx.send(AgentEvent::DeathMenuUpdated { offer: None });
                            }
                            let now = std::time::Instant::now();
                            // Preserve the legacy outbound throttle without publishing it as a received counter.
                            if let crate::state::ActionKind::CastMagic { spell_id, .. } = &kind {
                                if let Some(milliseconds) = ffxi_vocab::cast_time::spell_recast_time_ms(*spell_id as u16) {
                                    spell_recasts.outgoing(*spell_id as u16, milliseconds, now);
                                }
                            }
                            // The re-issue gate is optimistic (it guards our own
                            // send), but the bar it carries only starts when the
                            // server echoes MagicStart — see start_self_cast_bar.
                            if let Some(lock_ms) = kind.action_lock_ms(dat_cast_ms) {
                                cast_in_flight = Some(CastInFlight {
                                    lock_until: now
                                        + std::time::Duration::from_millis(u64::from(lock_ms)),
                                    bar: kind.cast_bar(dat_cast_ms).map(|(name, total_ms)| {
                                        CastBar {
                                            name,
                                            total_ms,
                                            started_at: None,
                                        }
                                    }),
                                });
                            }
                        }
                    }
                    Some(AgentCommand::Emote {
                        emote_id,
                        mode,
                        param,
                        target_id,
                        target_index,
                    }) => {
                        // Mirror of the LSB validator (0x05d_motion.cpp
                        // validate + bell note range): a send the server would
                        // drop silently is refused client-side with a reason.
                        let in_event = in_event(&dialog_session, &pending_event_end);
                        if let Some(reason) = emote_send_block_reason(emote_id, mode, param, in_event)
                        {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("emote not sent: {reason}"),
                            });
                            continue;
                        }
                        let target_index = target_index.unwrap_or(0);
                        let payload = build_subpacket_motion(
                            sub_seq,
                            target_id.unwrap_or(0),
                            target_index,
                            emote_id,
                            mode,
                            param,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "emote send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("emote send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::RequestEmoteList) => {
                        let payload = build_subpacket_emote_list_req(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "emote_list request send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("emote_list send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::RollDice) => {
                        let payload = build_subpacket_dice(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "dice request send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("dice send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::WidescanRequest) => {
                        let payload = build_subpacket_tracking_list(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "widescan list request send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("widescan request send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::WidescanTrack { act_index }) => {
                        let _ = event_tx.send(AgentEvent::WidescanTrackRequested);
                        let payload = build_subpacket_tracking_start(sub_seq, act_index);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "widescan track send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("widescan track send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::WidescanEnd) => {
                        let payload = build_subpacket_tracking_end(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "widescan end send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("widescan end send: {e}"),
                            });
                        }
                        // The server acknowledges c2s 0x0F6 with silence, not a
                        // 0x0F5 Lose, so the tracked state must clear locally
                        // like retail's client does — otherwise the compass
                        // pointer and map marker freeze on the last streamed
                        // position forever.
                        let _ = event_tx.send(AgentEvent::WidescanTrackStopped);
                    }
                    Some(AgentCommand::FishingRequest { mode, para, para2 }) => {
                        let payload = build_subpacket_fishing(
                            sub_seq,
                            self_char_id,
                            self_act_index.unwrap_or(0),
                            mode,
                            para,
                            para2,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "fishing request send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("fishing send: {e}"),
                            });
                        } else {
                            tracing::debug!(
                                target: "kuluu_session::fishing",
                                ?mode,
                                para,
                                para2,
                                packet = ?payload,
                                "fishing request sent"
                            );
                        }
                    }
                    // The reactor's fishing machine consumes Fish/FishingInput and emits
                    // Action{Fish} + FishingRequest; they never reach the session directly.
                    Some(AgentCommand::Fish) | Some(AgentCommand::FishingInput { .. }) => {}
                    Some(AgentCommand::ReturnToHomePoint) => {

                        let kind = crate::state::ActionKind::HomepointMenu { status_id: 0 };
                        let act_index = self_act_index.unwrap_or(0);
                        let payload = match build_subpacket_action(
                            sub_seq,
                            self_char_id,
                            act_index,
                            &kind,
                            in_event(&dialog_session, &pending_event_end),
                        ) {
                            Ok(payload) => payload,
                            Err(reason) => {
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("homepoint_return not sent: {reason}"),
                                });
                                continue;
                            }
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "homepoint_return send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("homepoint_return send: {e}"),
                            });
                        } else {
                            log_action_sent(self_char_id, act_index, &kind);
                        }
                    }
                    Some(AgentCommand::Follow { .. })
                    | Some(AgentCommand::Engage { .. })
                    | Some(AgentCommand::SetTargetLock { .. })
                    | Some(AgentCommand::PathTo { .. })
                    | Some(AgentCommand::Cancel)
                    | Some(AgentCommand::BankWhenFull { .. }) => {

                        let _ = event_tx.send(AgentEvent::Error {
                            message: "reactor goal command reached session loop \
                                      (reactor middleware not wired)"
                                .into(),
                        });
                    }
                    Some(AgentCommand::GuildShopList { sell }) => {
                        let side = if sell {
                            guild_shop::Side::Sell
                        } else {
                            guild_shop::Side::Buy
                        };
                        if guild_shop::begin_listing(&mut shop_session, side, &event_tx) {
                            let payload = build_subpacket_guild_list_req(sub_seq, sell);
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "guild_shop_list send failed");
                            }
                        }
                    }
                    Some(AgentCommand::GuildSell {
                        vendor_id,
                        item_no,
                        item_index,
                        qty,
                    }) => {
                        if guild_shop::sale_allowed(&shop_session, vendor_id, item_no, qty) {
                            let payload =
                                build_subpacket_guild_sell(sub_seq, item_no, item_index, qty);
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "guild_sell send failed");
                            }
                        } else {
                            tracing::warn!(item_no, item_index, qty, "guild sale dropped: stale");
                        }
                    }
                    Some(AgentCommand::ShopBuy {
                        shop_no,
                        shop_index,
                        qty,
                    }) => {
                        // A guild window buys by item number through its own
                        // request; the row index names a ware of its listing.
                        let payload = match shop_session
                            .open
                            .as_ref()
                            .and_then(|open| open.guild.as_ref())
                        {
                            Some(guild) => {
                                // A row the listing no longer holds sends item 0, which
                                // the server rejects as an invalid item.
                                let item_no = guild
                                    .stock
                                    .get(usize::from(shop_index))
                                    .map_or(0, |ware| ware.item_no);
                                build_subpacket_guild_buy(sub_seq, item_no, qty.clamp(1, 99) as u8)
                            }
                            None => build_subpacket_shop_buy(sub_seq, qty, shop_no, shop_index),
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "shop_buy send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("buy send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::ShopSellCancel) => {
                        shop_session.retire_appraisals();
                        shop_session.publish(&event_tx);
                    }
                    Some(AgentCommand::CloseShop) => {
                        shop_session.close(&event_tx);
                    }
                    Some(AgentCommand::ShopSellReq {
                        qty,
                        item_no,
                        item_index,
                    }) => {
                        shop_session.retire_appraisals();
                        shop_session.pending_sell = Some(PendingShopAppraisal {
                            item_no,
                            quantity: qty,
                            item_index,
                        });
                        shop_session.publish(&event_tx);
                        let payload =
                            build_subpacket_shop_sell_req(sub_seq, qty, item_no, item_index);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "shop_sell_req send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("sell appraise send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::ShopSellConfirm {
                        qty,
                        item_no,
                        item_index,
                    }) => {
                        // SHOP_SELL_SET is validated against the *immediately*
                        // preceding c2s packet — `m_LastPacketType`, stamped per
                        // accepted packet in vendor/server/src/map/packet_system.cpp
                        // ValidatedPacketHandler — so a position update between
                        // the request and the confirm gets the sale refused. The
                        // reference sent both packets together for a sale of two
                        // (docs/shop-transaction-observations.json), so both ride
                        // one datagram, whose header carries the last subpacket's
                        // sync.
                        let mut payload =
                            build_subpacket_shop_sell_req(sub_seq, qty, item_no, item_index);
                        sub_seq = sub_seq.wrapping_add(1);
                        payload.extend_from_slice(&build_subpacket_shop_sell_set(sub_seq));
                        sub_seq = sub_seq.wrapping_add(1);
                        // The sale ends the quote. The 0x03D that answers this
                        // request then finds no pending request and is dropped.
                        shop_session.retire_appraisals();
                        shop_session.publish(&event_tx);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "shop_sell_set send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("sell confirm send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::CancelBuff { icon }) => {
                        let payload = build_subpacket_buffcancel(sub_seq, icon);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "buffcancel send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("buff cancel send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::CheckTarget {
                        target_id,
                        target_index,
                        kind,
                    }) => {
                        if kind == crate::state::CheckKind::Check {
                            let _ = event_tx.send(AgentEvent::CheckCleared);
                        }
                        let payload = build_subpacket_equip_inspect(
                            sub_seq,
                            target_id,
                            target_index,
                            kind.as_u8(),
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "equip_inspect send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("check send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::OpenBazaar {
                        target_id,
                        target_index,
                    }) => {
                        // LSB rejects a BAZAAR_LIST while we still hold a
                        // BazaarID, and its BAZAAR_EXIT handler clears that id
                        // unconditionally (0x104_bazaar_exit.cpp GP_CLI_COMMAND_BAZAAR_EXIT::process), so leaving
                        // first makes re-browsing safe even from a stale view.
                        let exit = build_subpacket_bazaar_exit(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        let mut sent = map
                            .send_encrypted(&exit, datagram_header_id(sub_seq), server_last_seq)
                            .await;
                        if sent.is_ok() {
                            let payload =
                                build_subpacket_bazaar_list(sub_seq, target_id, target_index);
                            sub_seq = sub_seq.wrapping_add(1);
                            sent = map
                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                .await;
                        }
                        match sent {
                            Ok(()) => {
                                let _ = event_tx.send(AgentEvent::BazaarOpened {
                                    seller_id: target_id,
                                    seller_index: target_index,
                                    seller_name: name_cache
                                        .get(&target_id)
                                        .cloned()
                                        .unwrap_or_default(),
                                });
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "bazaar_list send failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("bazaar open send: {e}"),
                                });
                            }
                        }
                    }
                    Some(AgentCommand::BuyBazaarItem { index, quantity }) => {
                        let payload = build_subpacket_bazaar_buy(sub_seq, index, quantity);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "bazaar_buy send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("bazaar buy send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::SetConfigFlag { flag, change }) => {
                        let raise = change.raises(flag, config_flags);
                        let payload = build_subpacket_config_flags(sub_seq, flag.bits(), raise);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, ?flag, raise, "config flag send failed");
                        }
                    }
                    Some(AgentCommand::SetChatFilters { low, high }) => {
                        let payload = build_subpacket_chat_filters(sub_seq, config_flags, low, high);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, low, high, "chat filter send failed");
                        } else {
                            // The reference filters from the words it just set; the
                            // server's echo is not awaited.
                            let _ = event_tx.send(AgentEvent::ChatFilterWordsReceived {
                                words: [low, high],
                            });
                        }
                    }
                    Some(AgentCommand::SetSearchCommentLine { line, text }) => {
                        if let Some(slot) = search_comment.get_mut(usize::from(line)) {
                            *slot = text
                                .chars()
                                .filter(char::is_ascii)
                                .take(codec::SEARCH_COMMENT_LINE_LEN)
                                .collect();
                        }
                    }
                    Some(AgentCommand::RegisterSearchComment) => {
                        let empty = search_comment.iter().all(String::is_empty);
                        if empty || search_comment_sent.as_ref() != Some(&search_comment) {
                            let payload = build_subpacket_search_comment(
                                sub_seq,
                                &search_comment,
                                session_started_unix,
                            );
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                .await
                            {
                                tracing::warn!(error = %e, "search comment send failed");
                            } else {
                                search_comment_sent = Some(search_comment.clone());
                            }
                        }
                    }
                    Some(AgentCommand::SetJobMasteryDisplay { shown }) => {
                        let payload = build_subpacket_job_mastery_display(sub_seq, shown);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, shown, "job mastery display send failed");
                        }
                    }
                    Some(AgentCommand::CloseBazaar) => {
                        let payload = build_subpacket_bazaar_exit(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "bazaar_exit send failed");
                        }
                        let _ = event_tx.send(AgentEvent::BazaarClosed);
                    }
                    Some(
                        own @ (AgentCommand::BeginBazaarPricing
                        | AgentCommand::SetBazaarPrice { .. }
                        | AgentCommand::OpenOwnBazaar
                        | AgentCommand::SetBazaarMessage { .. }),
                    ) => {
                        let payload = match &own {
                            AgentCommand::BeginBazaarPricing => build_subpacket_bazaar_close(sub_seq),
                            AgentCommand::SetBazaarPrice { index, price } => {
                                build_subpacket_bazaar_itemset(sub_seq, *index, *price)
                            }
                            AgentCommand::SetBazaarMessage { message } => {
                                build_subpacket_bazaar_message(sub_seq, message.as_bytes())
                            }
                            _ => build_subpacket_bazaar_open(sub_seq),
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, ?own, "own bazaar send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("own bazaar send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::AhBrowse { category, sorts }) => {
                        spawn_ah_search(
                            &ah_search_inflight,
                            &event_tx,
                            search_endpoint.clone(),
                            AhSearchQuery::Browse { category, sorts },
                        );
                    }
                    Some(AgentCommand::AhHistory { item_id, stack }) => {
                        spawn_ah_search(
                            &ah_search_inflight,
                            &event_tx,
                            search_endpoint.clone(),
                            AhSearchQuery::History { item_id, stack },
                        );
                    }
                    Some(AgentCommand::AhBid {
                        item_id,
                        stack,
                        price,
                    }) => {
                        // LSB's PacketValidator drops the whole 0x04E when
                        // BidPrice is outside 1..=999_999_999 — no reply ever
                        // comes back, so reject it here instead.
                        if !auc_price_valid(price, &event_tx) {
                            continue;
                        }
                        let payload = build_subpacket_auc_bid(
                            sub_seq,
                            price,
                            item_id,
                            crate::auction::stacks_wire(stack),
                            crate::auction::AUCTION_BID_WORK_INDEX,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        match map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            Ok(()) => {
                                let _ = event_tx.send(AgentEvent::AuctionOpStarted {
                                    op: crate::state::AuctionBusy::PlacingBid,
                                });
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "auc bid send failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("auction bid send: {e}"),
                                });
                            }
                        }
                    }
                    Some(AgentCommand::AhSell {
                        inventory_slot,
                        stack,
                        price,
                    }) => match inv_mirror.get(&inventory_slot) {
                        // Commission shares BidPrice's validator range; see AhBid.
                        Some(_) if !auc_price_valid(price, &event_tx) => {}
                        Some(&(item_no, _, _)) => match auction.request_sell(
                            inventory_slot,
                            item_no,
                            stack,
                            price,
                            std::time::Instant::now(),
                        ) {
                            Ok(sell) => {
                                let _ = event_tx.send(AgentEvent::AuctionSellRequested);
                                let payload = build_subpacket_auc_ask_commit(
                                    sub_seq,
                                    sell.price,
                                    sell.inventory_slot as u16,
                                    sell.item_no,
                                    crate::auction::stacks_wire(sell.stack),
                                );
                                sub_seq = sub_seq.wrapping_add(1);
                                if let Err(e) = map
                                    .send_encrypted(
                                        &payload,
                                        datagram_header_id(sub_seq),
                                        server_last_seq,
                                    )
                                    .await
                                {
                                    tracing::warn!(error = %e, "auc ask_commit send failed");
                                    let _ = event_tx.send(AgentEvent::Error {
                                        message: format!("auction sell send: {e}"),
                                    });
                                }
                            }
                            Err(refusal) => {
                                tracing::debug!(?refusal, inventory_slot, "auction sell refused");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: "auction sell: another sale is awaiting the server"
                                        .into(),
                                });
                            }
                        },
                        None => {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!(
                                    "auction sell: no item in inventory slot {inventory_slot}"
                                ),
                            });
                        }
                    },
                    Some(AgentCommand::AhSellConfirm) => match auction.confirm_sell(
                        |slot| inv_mirror.get(&slot).map(|&(item_no, _, _)| item_no),
                        std::time::Instant::now(),
                    ) {
                        Ok((sell, work_index)) => {
                            let payload = build_subpacket_auc_lot_in(
                                sub_seq,
                                sell.price,
                                sell.inventory_slot as u16,
                                crate::auction::stacks_wire(sell.stack),
                                work_index,
                            );
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "auc lot_in send failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("auction sell confirm send: {e}"),
                                });
                            }
                        }
                        Err(refusal) => {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: match refusal {
                                    crate::auction::SellRefusal::InventoryChanged => {
                                        "auction sell confirm: the quoted item moved; request a new quote"
                                    }
                                    _ => "auction sell confirm: no fee quote pending",
                                }
                                .into(),
                            });
                        }
                    },
                    Some(AgentCommand::AhSalesStatus) => {
                        let payload = build_subpacket_auc_info(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "auc info send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("auction sales status send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::AhCancelSale { slot }) => {
                        if (slot as usize) >= crate::state::AUCTION_SLOTS {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("auction cancel: slot {slot} out of range"),
                            });
                        } else {
                            let payload = build_subpacket_auc_lot_cancel(sub_seq, slot as i8);
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "auc lot_cancel send failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("auction cancel send: {e}"),
                                });
                            }
                        }
                    }
                    Some(
                        command @ (AgentCommand::PartyInvite { .. }
                        | AgentCommand::PartyRespond { .. }
                        | AgentCommand::PartyLeave
                        | AgentCommand::PartyBreakup
                        | AgentCommand::PartyKick { .. }
                        | AgentCommand::PartyLeader { .. }
                        | AgentCommand::PartyMemberList),
                    ) => {
                        // Party commands (kuluu-next-5te). The wire layouts and the
                        // silent unknown-name case follow the reference capture.
                        let payload = match &command {
                            AgentCommand::PartyInvite { name } => {
                                match party_invite_target(name, &name_cache, Some(self_char_id)) {
                                    Some(id) => Some(build_subpacket_group_invite(sub_seq, id)),
                                    None => {
                                        tracing::info!(%name, "party invite: name not known; nothing sent");
                                        None
                                    }
                                }
                            }
                            AgentCommand::PartyRespond { accept } => {
                                Some(build_subpacket_group_response(sub_seq, *accept))
                            }
                            AgentCommand::PartyLeave => Some(build_subpacket_group_leave(sub_seq)),
                            AgentCommand::PartyKick { name } => {
                                Some(build_subpacket_group_kick(sub_seq, name))
                            }
                            AgentCommand::PartyLeader { name } => {
                                Some(build_subpacket_group_leader(sub_seq, name))
                            }
                            AgentCommand::PartyMemberList => {
                                Some(build_subpacket_group_checkid(sub_seq))
                            }
                            _ => Some(build_subpacket_group_breakup(sub_seq)),
                        };
                        if let Some(payload) = payload {
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                .await
                            {
                                tracing::warn!(error = %e, "party command send failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("party command send: {e}"),
                                });
                            } else if matches!(command, AgentCommand::PartyRespond { .. }) {
                                let _ = event_tx.send(AgentEvent::PartyInvitation { from: None });
                            } else if matches!(command, AgentCommand::PartyMemberList) {
                                let _ = event_tx.send(AgentEvent::PartyMemberListRequested);
                            }
                        }
                    }
                    Some(AgentCommand::NpcTrade {
                        target_id,
                        target_index,
                        offer,
                    }) => {
                        let payload = match build_subpacket_item_transfer(
                            sub_seq,
                            target_id,
                            target_index,
                            &offer,
                        ) {
                            Ok(payload) => payload,
                            Err(reason) => {
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("npc trade: {reason}"),
                                });
                                continue;
                            }
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, target_id, "npc trade send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("npc trade send: {e}"),
                            });
                        }
                    }
                    Some(
                        command @ (AgentCommand::TradeRequest { .. }
                        | AgentCommand::TradeRespond { .. }
                        | AgentCommand::TradeSetSlot { .. }),
                    ) => {
                        let left = matches!(
                            command,
                            AgentCommand::TradeRespond {
                                response: crate::state::TradeResponse::Cancel
                            }
                        );
                        let payload = match command {
                            AgentCommand::TradeRequest {
                                target_id,
                                target_index,
                            } => build_subpacket_trade_req(sub_seq, target_id, target_index),
                            AgentCommand::TradeRespond { response } => {
                                build_subpacket_trade_res(sub_seq, response.kind())
                            }
                            AgentCommand::TradeSetSlot {
                                trade_index,
                                inv_index,
                                item_no,
                                count,
                            } => build_subpacket_trade_list(
                                sub_seq,
                                trade_index,
                                inv_index,
                                item_no,
                                count,
                            ),
                            _ => unreachable!("matched trade commands only"),
                        };
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "player trade send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("player trade send: {e}"),
                            });
                        } else if left {
                            let _ = event_tx.send(AgentEvent::TradeLeft);
                        }
                    }
                    Some(AgentCommand::Synthesize {
                        crystal,
                        crystal_index,
                        materials,
                    }) => {
                        let payload = build_subpacket_combine_ask(
                            sub_seq,
                            crystal,
                            crystal_index,
                            &materials,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        tracing::info!(crystal, crystal_index, ?materials, "c2s 0x096 synthesis request");
                        if let Err(error) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(%error, "synthesis request send failed");
                        }
                    }
                    Some(AgentCommand::RemoveObjective { id }) => {
                        let payload = build_subpacket_remove_objective(sub_seq, id);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(error) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(%error, id, "objective removal send failed");
                        }
                    }
                    Some(AgentCommand::RequestConquest) => {
                        let payload = build_subpacket_conquest(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(error) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(%error, "conquest request send failed");
                        }
                    }
                    Some(
                        command @ (AgentCommand::LinkshellName { .. }
                        | AgentCommand::LinkshellEquip { .. }
                        | AgentCommand::LinkshellUnequip { .. }
                        | AgentCommand::LinkshellCreatePearl { .. }
                        | AgentCommand::LinkshellSetRank { .. }
                        | AgentCommand::LinkshellKick { .. }),
                    ) => {
                        for payload in linkshell_requests(&command, sub_seq) {
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(error) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(%error, "linkshell request send failed");
                            }
                        }
                    }
                    Some(AgentCommand::LinkshellRoster { shell_id, request }) => {
                        // The search server answers on its own connection; the
                        // map session only announces the pending query.
                        let _ = event_tx.send(AgentEvent::LinkshellRosterRequested {
                            shell_id,
                            request,
                        });
                        spawn_linkshell_roster(&event_tx, search_endpoint.clone(), shell_id, request);
                    }
                    Some(AgentCommand::PlayerSearch {
                        revision,
                        scope,
                        job,
                        levels,
                        zones,
                        name,
                    }) => {
                        let _ = event_tx.send(AgentEvent::PlayerSearchRequested { revision, scope });
                        spawn_player_search(
                            &event_tx,
                            search_endpoint.clone(),
                            revision,
                            scope,
                            ffxi_proto::search::PlayerSearchFilter { job, levels },
                            current_zone_id,
                            zones,
                            name,
                        );
                    }
                    Some(AgentCommand::RequestCurrencies { page }) => {
                        let payload = build_subpacket_currencies(sub_seq, page);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, page, "currencies request send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("currencies request send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::SetUnityChat { active }) => {
                        let payload = build_subpacket_unity_chat_setting(sub_seq, active);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, active, "unity chat setting send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("unity chat setting send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::LinkRequestCancel { target_id }) => {
                        let payload = build_subpacket_link_request_cancel(sub_seq, target_id);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, target_id, "link request cancel send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("link request cancel send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::ItemSearch { name }) => {
                        let payload = build_subpacket_item_search(sub_seq, &name);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "item search send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("item search send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::StyleLock { mode }) => {
                        let payload = build_subpacket_style_lock(sub_seq, mode);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, mode = ?mode, "style lock send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("style lock send: {e}"),
                            });
                        } else {
                            tracing::info!(sub_seq, mode = ?mode, byte = mode.as_u8(), "sent 0x053 LOCK_STYLE");
                        }
                    }
                    Some(AgentCommand::Heal { mode }) => {
                        let payload = build_subpacket_camp(sub_seq, mode);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, mode = ?mode, "camp send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("heal send: {e}"),
                            });
                        } else {

                            is_healing = match mode {
                                HealMode::On => true,
                                HealMode::Off => false,
                                HealMode::Toggle => !is_healing,
                            };
                            tracing::info!(?mode, is_healing, "camp send (0x0E8)");
                        }
                    }
                    Some(AgentCommand::Sit { mode }) => {
                        let payload = build_subpacket_sit(sub_seq, mode);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, mode = ?mode, "sit send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("sit send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::Equip {
                        container,
                        container_index,
                        equip_slot,
                    }) => {

                        let (payload, next_seq) = build_equip_and_status_request(
                            sub_seq,
                            container_index,
                            equip_slot,
                            container,
                        );
                        sub_seq = next_seq;
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "equip_set send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("equip_set send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::EditAutomatonSet {
                        slot,
                        value,
                        previous,
                        sub,
                        opaque_prefix,
                    }) => {
                        if let Some(edit) = ffxi_proto::automaton::SetEditRequest::new(
                            sub,
                            opaque_prefix,
                            usize::from(slot),
                            previous,
                            value,
                        ) {
                            let payload = build_subpacket_automaton_edit(sub_seq, &edit);
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "automaton set edit failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("automaton set edit: {e}"),
                                });
                            }
                        }
                    }
                    Some(AgentCommand::EditBlueMagicSet {
                        table,
                        opaque_prefix,
                        selected,
                        slot,
                        command,
                    }) => {
                        let record = ffxi_proto::self_blue_magic::ExtendedJob {
                            job: ffxi_proto::self_blue_magic::BLUE_MAGE_JOB,
                            table: usize::from(table),
                            opaque_prefix,
                            selected,
                        };
                        let request = match slot {
                            Some(slot) => record.slot_edit(usize::from(slot), command),
                            None => record.remove_all(),
                        };
                        match request {
                            Ok(request) => {
                                let payload = build_subpacket_slot_edit(sub_seq, &request);
                                sub_seq = sub_seq.wrapping_add(1);
                                if let Err(e) = map
                                    .send_encrypted(
                                        &payload,
                                        datagram_header_id(sub_seq),
                                        server_last_seq,
                                    )
                                    .await
                                {
                                    tracing::warn!(error = %e, "blue magic set edit failed");
                                    let _ = event_tx.send(AgentEvent::Error {
                                        message: format!("blue magic set edit: {e}"),
                                    });
                                }
                            }
                            Err(e) => tracing::warn!(error = %e, "blue magic set edit refused"),
                        }
                    }
                    Some(AgentCommand::EditMonstrosity { edit }) => match edit.encode() {
                        Ok(request) => {
                            let payload = build_subpacket_monstrosity_edit(sub_seq, &request);
                            sub_seq = sub_seq.wrapping_add(1);
                            if let Err(e) = map
                                .send_encrypted(
                                    &payload,
                                    datagram_header_id(sub_seq),
                                    server_last_seq,
                                )
                                .await
                            {
                                tracing::warn!(error = %e, "monstrosity edit failed");
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("monstrosity edit: {e}"),
                                });
                            }
                        }
                        Err(e) => tracing::warn!(error = %e, "monstrosity edit refused"),
                    },
                    Some(AgentCommand::RequestCharacterStatus) => {
                        let payload = build_subpacket_clistatus(sub_seq);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "character status request failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("character status request: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::StackInventory { container }) => {
                        if !item_stack_allowed(
                            &mut last_item_stack,
                            container,
                            std::time::Instant::now(),
                        ) {
                            tracing::info!(
                                container,
                                "item_stack throttled (<1.1s) to avoid lightluggage kick"
                            );
                        } else {
                            match build_subpacket_item_stack(
                                sub_seq,
                                container,
                                in_event(&dialog_session, &pending_event_end),
                            ) {
                                Err(reason) => {
                                    let _ = event_tx.send(AgentEvent::Error {
                                        message: format!("item_stack not sent: {reason}"),
                                    });
                                }
                                Ok(payload) => {
                                    tracing::info!(container, "sending 0x03A ITEM_STACK");
                                    sub_seq = sub_seq.wrapping_add(1);
                                    if let Err(e) = map
                                        .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                        .await
                                    {
                                        tracing::warn!(error = %e, "item_stack send failed");
                                        let _ = event_tx.send(AgentEvent::Error {
                                            message: format!("item_stack send: {e}"),
                                        });
                                    }
                                }
                            }
                        }
                    }
                    // Lot and pass are fire-and-forget: the server answers with
                    // 0x0D3, and silently ignores a repeat on a slot this
                    // character already acted on
                    // (vendor/server/src/map/packets/c2s/0x041_trophy_entry.cpp).
                    // Fire-and-forget: the server has nothing to answer with,
                    // it just saves PChar->loc.boundary
                    // (vendor/server/src/map/packets/c2s/0x0f2_submapchange.cpp).
                    Some(AgentCommand::ReportSubArea { sub_area }) => {
                        let payload = build_subpacket_submapchange(
                            sub_seq,
                            ffxi_proto::map::submap::state::GENERAL,
                            sub_area,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "submapchange send failed");
                        }
                    }
                    // The renderer's finish report for a 0x2C SCHEDULOR routine:
                    // releases the event VM's pending hold on it so the 0x53
                    // past it advances on the next tick. No server traffic.
                    // research/XiEvents/OpCodes/0x002C.md
                    Some(AgentCommand::CutsceneMotionDone { actor, key }) => {
                        dialog_session.motion_done(actor, key);
                    }
                    Some(AgentCommand::ZoneArrivalReady) => {
                        zone_arrival_ready = true;
                    }
                    Some(AgentCommand::TreasureLot {
                        slot,
                        inventory_slot,
                    }) => {
                        let payload = build_subpacket_trophy_lot(sub_seq, slot, inventory_slot);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "treasure lot send failed");
                        }
                    }
                    Some(AgentCommand::TreasurePass { slot }) => {
                        let payload = build_subpacket_trophy_pass(sub_seq, slot);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "treasure pass send failed");
                        }
                    }
                    Some(AgentCommand::TextInput { text }) => {
                        // Only the delivery-box recipient prompt takes free
                        // text; ignore stray input otherwise.
                        if awaiting_recipient {
                            awaiting_recipient = false;
                            let name = text.trim().to_string();
                            if name.is_empty() {
                                // Cleared entry: unlock any recipient and
                                // re-render the Send panel.
                                if let Some(dialog) = local_menu.set_recipient(None) {
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                                }
                            } else {
                                // Verify the name server-side (0x04D Query)
                                // before locking it; PBX_RESULT settles it.
                                locked_recipient = None;
                                if let Some(name) =
                                    recipient_lookup.request(name, std::time::Instant::now())
                                {
                                    send_recipient_query(
                                        map,
                                        &mut recipient_lookup,
                                        name,
                                        &mut sub_seq,
                                        server_last_seq,
                                        &event_tx,
                                    )
                                    .await;
                                }
                            }
                        }
                    }
                    Some(AgentCommand::DeliveryBox { op }) => {
                        // Track menu_driven=false so agent-driven flows don't
                        // re-render dialog menus on settle.
                        let mut op = op;
                        match &op {
                            crate::state::DeliveryBoxOp::PostOpen => {
                                dbox.request_open(crate::state::DeliveryBoxNo::Incoming, false);
                                locked_recipient = None;
                                recipient_lookup.cancel();
                            }
                            crate::state::DeliveryBoxOp::DeliOpen => {
                                dbox.request_open(crate::state::DeliveryBoxNo::Outgoing, false);
                                locked_recipient = None;
                                recipient_lookup.cancel();
                            }
                            crate::state::DeliveryBoxOp::PostClose { .. } => {
                                locked_recipient = None;
                                recipient_lookup.cancel();
                            }
                            _ => {}
                        }
                        // The recipient Query records the name so RecipientCheck
                        // settles it, and projects "(checking…)" to the screen.
                        if let crate::state::DeliveryBoxOp::Query { recipient } = &op {
                            let name = recipient.clone();
                            locked_recipient = None;
                            let _ = event_tx.send(AgentEvent::DeliveryBoxUpdated {
                                box_no: crate::state::DeliveryBoxNo::Outgoing,
                                update: crate::state::DeliveryBoxUpdate::RecipientPending {
                                    name: name.clone(),
                                },
                            });
                            if let Some(name) =
                                recipient_lookup.request(name, std::time::Instant::now())
                            {
                                send_recipient_query(
                                    map,
                                    &mut recipient_lookup,
                                    name,
                                    &mut sub_seq,
                                    server_last_seq,
                                    &event_tx,
                                )
                                .await;
                            }
                            continue;
                        }
                        // Inject the session-authoritative locked recipient so the
                        // viewer never has to re-supply it on Set.
                        if let crate::state::DeliveryBoxOp::Set { recipient, .. } = &mut op {
                            if let Some(locked) = &locked_recipient {
                                *recipient = locked.clone();
                            } else if recipient_lookup.pending() {
                                // An unverified name cannot address a parcel.
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: "[delivery] Recipient check still pending.".into(),
                                });
                                continue;
                            }
                        }
                        send_pbx(map, &op, &mut sub_seq, server_last_seq, &event_tx).await;
                    }
                    Some(AgentCommand::DeliveryTake { slot }) => {
                        // Accept→Get chain (Get depends on the Accept ack).
                        match dbox.request_take(slot, std::time::Instant::now()) {
                            Some(op) => {
                                send_pbx(map, &op, &mut sub_seq, server_last_seq, &event_tx).await;
                            }
                            None => tracing::debug!(slot, "delivery take refused: another take is in flight"),
                        }
                    }
                    Some(AgentCommand::DebugDrive { .. })
                    | Some(AgentCommand::DebugHeights)
                    | Some(AgentCommand::Screenshot { .. })
                    | Some(AgentCommand::ParticleCensus { .. })
                    | Some(AgentCommand::MotionTrace { .. }) => {
                        // GUI-only debug driving: consumed by the native input
                        // path via DebugControlHandle (the agent-socket decoder),
                        // never the network session. No-op here (headless/mcp).
                    }
                    Some(AgentCommand::MoveItem {
                        quantity,
                        from_container,
                        to_container,
                        from_slot,
                        to_slot,
                    }) => {
                        let payload = build_subpacket_item_move(
                            sub_seq,
                            quantity,
                            from_container,
                            to_container,
                            from_slot,
                            to_slot,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "item_move send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("item_move send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::DropItem {
                        container,
                        index,
                        quantity,
                    }) => {
                        let payload =
                            build_subpacket_item_dump(sub_seq, quantity, container, index);
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "item_dump send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("item_dump send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::UseItem {
                        container,
                        slot,
                        item_no: _,
                        target_id,
                        target_index,
                    }) => {
                        let payload = build_subpacket_item_use(
                            sub_seq,
                            target_id,
                            target_index,
                            container,
                            slot,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "use_item send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("use_item send: {e}"),
                            });
                        }
                    }
                    Some(AgentCommand::RequestZoneChange { line_id }) => {
                        // An event can walk the player across a zone line.
                        // The server ignores the request until the event ends.
                        if in_event(&dialog_session, &pending_event_end) {
                            tracing::debug!(line_id, "zone change request dropped during an event");
                            continue;
                        }
                        let Some(act_index) = self_act_index else {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: "RequestZoneChange before self ActIndex \
                                          known (no CHAR_PC for self yet)"
                                    .into(),
                            });
                            continue;
                        };
                        tracing::info!(
                            line_id,
                            pos = format!(
                                "({:.2},{:.2},{:.2})",
                                self_pos.pos.x, self_pos.pos.y, self_pos.pos.z,
                            ),
                            "sending 0x05E MAPRECT",
                        );
                        let payload = build_subpacket_maprect(
                            sub_seq,
                            line_id,
                            self_pos.pos.x,
                            self_pos.pos.y,
                            self_pos.pos.z,
                            act_index,
                        );
                        sub_seq = sub_seq.wrapping_add(1);
                        if let Err(e) = map
                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                            .await
                        {
                            tracing::warn!(error = %e, "MAPRECT send failed");
                            let _ = event_tx.send(AgentEvent::Error {
                                message: format!("MAPRECT send: {e}"),
                            });
                        } else {
                            pending_maprect = Some((std::time::Instant::now(), line_id));
                        }
                    }
                    Some(AgentCommand::MogHouseExit { kind }) => {
                        send_mog_house_exit(
                            map,
                            kind,
                            self_pos,
                            self_act_index,
                            &mut sub_seq,
                            server_last_seq,
                            &mut pending_maprect,
                            &event_tx,
                        )
                        .await;
                    }
                    Some(AgentCommand::ChangeJob { main_job, sub_job }) => {
                        // Never update job state optimistically: LSB validation
                        // failures are silent drops; state refreshes via the
                        // follow-up 0x01B/0x061/0x0DF burst.
                        send_myroom_job(
                            map,
                            main_job,
                            sub_job,
                            &mut sub_seq,
                            server_last_seq,
                            &event_tx,
                        )
                        .await;
                    }
                    Some(AgentCommand::MarkKeyItemsSeen { table_index, ids }) => {
                        tracing::debug!(table_index, "key-item mark-seen queued");
                        pending_key_items_seen.enqueue(table_index, ids);
                    }
                    Some(AgentCommand::OpenMogMenu) => {
                        if dialog_session.active_end().is_none() {
                            // Soft warning only: MISC_MOGMENU zones (nomad moogles)
                            // are legal and the client cannot see that zone flag.
                            if mog.myroom.is_none() && !mog.mog_zone_flag {
                                let _ = event_tx.send(AgentEvent::ChatLine {
                                    line: ChatLine {
                                        spans: Vec::new(),
                                        channel: ChatChannel::System,
                                        sender: "<client>".into(),
                                        text: "Mog Menu opened outside a Mog House — the \
                                               server silently drops job changes unless \
                                               this zone allows the Mog Menu."
                                            .into(),
                                        server_ts: 0,
                                        relation: None,
                                    },
                                });
                            }
                            local_menu.set_house(
                                kuluu_snapshot::mog_house_is_home(Some(current_zone_id), mog.nation),
                                mog.house_open,
                            );
                            let dialog = local_menu
                                .open_mog_menu(mog.job_info);
                            let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                        }
                    }
                }
            }
            _ = event_tick.tick() => {
                // The participant load runs on the event tick: a request leaves
                // within one event frame of its time, and the event begins on
                // the frame its start pass ends rather than on the coarser
                // session tick.
                if let Some(mut load) = event_actor_load.take() {
                    let step = if load.trigger.event_zone != current_zone_id {
                        EventLoadStep::Dropped
                    } else if let Some(own) = self_act_index {
                        load.set_step_period(send_cadence.interval());
                        load.step(std::time::Instant::now(), own, |index| {
                            entity_present(&kind_cache, index)
                        })
                    } else {
                        EventLoadStep::Waiting
                    };
                    match step {
                        EventLoadStep::Request(index) => {
                            let payload = build_subpacket_actor_request(sub_seq, index);
                            sub_seq = sub_seq.wrapping_add(1);
                            event_actor_load = Some(load);
                            match map
                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                .await
                            {
                                Ok(()) => send_cadence
                                    .sent(std::time::Instant::now(), map.unacked_datagrams()),
                                Err(e) => {
                                    tracing::warn!(error = %e, "event participant request send failed");
                                }
                            }
                        }
                        EventLoadStep::Waiting => event_actor_load = Some(load),
                        EventLoadStep::Ready => {
                            dialog_session
                                .set_player_position(event_transport::event_position(self_pos));
                            begin_server_event(
                                map,
                                &mut sub_seq,
                                server_last_seq,
                                current_zone_id,
                                &mut self_pos,
                                &mut dialog_session,
                                load.trigger,
                                &event_tx,
                                &mut cutscene,
                                &mut pending_event_end,
                                &mut auto_event_end,
                                &name_cache,
                                &target_cache,
                            )
                            .await;
                        }
                        EventLoadStep::Dropped => {
                            // A load that outlived its zone never begins; the event
                            // mode it opened ends with it.
                            cutscene.end(
                                crate::event_dialog::EventSessionExit::Cancelled,
                                &event_tx,
                            );
                        }
                    }
                }
                // An authored snap drew the player elsewhere without moving the
                // real position; draw it back once the event is gone.
                if dialog_session.take_snap_release() {
                    let _ = event_tx.send(AgentEvent::PositionChanged { pos: self_pos });
                }
                // Carry a scene holding on a timed wait (0x1C/0x6F). Without
                // this the VM runs a cutscene to its end in the tick the player
                // answers, and every cue lands on one frame.
                if let Some(step) = event_transport::prepare(
                        &mut dialog_session, event_transport::Drive::Tick(EVENT_TICK_PERIOD.as_secs_f32()), current_zone_id,
                        &pending_event_end, &mut sub_seq, &mut self_pos, &event_tx,
                    ) {
                    let (advance, cues, dialogs) = step
                        .send(map, server_last_seq, &mut dialog_session, &mut pending_event_end)
                        .await?;
                    for cue in cues {
                        cutscene.push(cue, &event_tx);
                    }
                    publish_event_dialogs(dialogs, &event_tx, &cutscene, &target_cache, &name_cache, dialog_session.item_wording());
                    if dialog_session.take_frame_closed() {
                        let _ = event_tx.send(AgentEvent::DialogDismissed);
                    }
                    match advance {
                        crate::event_dialog::Advance::Frame(mut dialog) => {
                            attribute_event_speaker(&mut dialog, &cutscene, &target_cache, &name_cache);
                            emit_event_speech_to_chat(&event_tx, &dialog, dialog_session.item_wording());
                            let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
                        }
                        crate::event_dialog::Advance::Ended { error, .. } => {
                            // A stalled or stopped event ends with its cancel
                            // line in chat and the scope closed as a cancel.
                            let stalled = error.is_some();
                            if let Some(line) = error {
                                let _ = event_tx.send(AgentEvent::Error { message: line });
                            }
                            cutscene.end(
                                if stalled {
                                    crate::event_dialog::EventSessionExit::Cancelled
                                } else {
                                    crate::event_dialog::EventSessionExit::ScriptEnded
                                },
                                &event_tx,
                            );
                            let _ = event_tx.send(AgentEvent::EventEnded);
                        }
                        crate::event_dialog::Advance::Waiting => {}
                    }
                }
            }
            _ = tick.tick() => {
                // A tick that fires long after its slot means this task was not
                // scheduled: OS starvation or a blocked worker, not a quiet link.
                let now = std::time::Instant::now();
                if let Some(prev) = last_tick_at.replace(now) {
                    let late = now.saturating_duration_since(prev).saturating_sub(SESSION_TICK_PERIOD);
                    if late > std::time::Duration::from_secs(1) {
                        tracing::warn!(late_ms = late.as_millis() as u64, "keepalive tick fired late");
                    }
                }
                spell_recasts.publish(std::time::Instant::now());
                chat_receipts.level_ups_mut().release(
                    std::time::Instant::now(),
                    |id| kind_cache.contains_key(&id),
                    &event_tx,
                );
                // A Query without a reply fails visibly instead of pending forever.
                let (expired, next) = recipient_lookup.expire(std::time::Instant::now());
                if let Some(name) = expired {
                    let _ = event_tx.send(AgentEvent::DeliveryBoxUpdated {
                        box_no: crate::state::DeliveryBoxNo::Outgoing,
                        update: crate::state::DeliveryBoxUpdate::RecipientCheck {
                            ok: false,
                            same_account: false,
                        },
                    });
                    // The reference prints nothing for a failed check, so the
                    // timeout goes to the dev-HUD-only debug channel.
                    tracing::warn!(%name, "no reply to the delivery recipient Query");
                    let _ = event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::Debug,
                            sender: "<client>".into(),
                            text: format!("[delivery] No reply while checking {name}."),
                            server_ts: 0,
                            relation: None,
                        },
                    });
                }
                if let Some(next) = next {
                    send_recipient_query(
                        map,
                        &mut recipient_lookup,
                        next,
                        &mut sub_seq,
                        server_last_seq,
                        &event_tx,
                    )
                    .await;
                }

                // Advance the cast bar and clear the action lock when it expires.
                if let Some(c) = &cast_in_flight {
                    let now = std::time::Instant::now();
                    let started = c.bar.as_ref().and_then(|b| b.started_at.map(|t| (b, t)));
                    if let Some((bar, started_at)) = started {
                        let elapsed = started_at.elapsed().as_millis() as u32;
                        let _ = event_tx.send(AgentEvent::SelfCastProgress {
                            elapsed_ms: elapsed.min(bar.total_ms),
                        });
                    }
                    if now >= c.lock_until {
                        if started.is_some() {
                            let _ = event_tx
                                .send(AgentEvent::SelfCastEnded { interrupted: false });
                        }
                        cast_in_flight = None;
                    }
                }

                {
                    let (total_sent, total_recv) = map.traffic_totals();
                    net_health.tick(
                        std::time::Instant::now(),
                        last_recv.elapsed(),
                        total_sent,
                        total_recv,
                    );
                    if last_net_emit.elapsed() >= std::time::Duration::from_millis(500) {
                        last_net_emit = std::time::Instant::now();
                        let sample = net_health.snapshot();
                        let _ = event_tx.send(AgentEvent::NetStats {
                            stats: crate::state::NetStats {
                                send_bps: sample.send_bps,
                                recv_bps: sample.recv_bps,
                                send_health: sample.send_health,
                                recv_health: sample.recv_health,
                            },
                        });
                    }
                }

                if let Some((sent_at, line_id)) = pending_maprect {
                    if sent_at.elapsed() > std::time::Duration::from_secs(3) {
                        // Diagnostic only: retail prints no chat line here.
                        tracing::warn!(
                            line_id,
                            elapsed_ms = sent_at.elapsed().as_millis() as u64,
                            "MAPRECT watchdog: no server response; a pending server \
                             event may block 0x05E",
                        );
                        pending_maprect = None;
                    }
                }

                match (pending_event_end.is_empty(), pending_event_end_since.is_some()) {
                    (false, false) => {
                        pending_event_end_since = Some(std::time::Instant::now());
                        pending_event_end_anchor = Some(self_pos.pos);
                        walk_warning_sent = false;
                    }
                    (true, true) => {
                        pending_event_end_since = None;
                        pending_event_end_anchor = None;
                    }
                    _ => {}
                }
                let watchdog_fires = event_end.dev_release()
                    && pending_event_end_since.is_some_and(|t| t.elapsed() > PENDING_EVENT_END_GRACE);
                let walk_dist = pending_event_end_anchor.map(|anchor| {
                    let dx = self_pos.pos.x - anchor.x;
                    let dy = self_pos.pos.y - anchor.y;
                    let dz = self_pos.pos.z - anchor.z;
                    (dx * dx + dy * dy + dz * dz).sqrt()
                });
                let walked_away = should_release_on_walkaway(event_end.dev_release(), dialog_session.controls_player_position(), walk_dist);
                // The baseline prints no client line for an open event.
                let moved_during_event = event_end != EventEndPolicy::PlayerDriven
                    && !walked_away
                    && !dialog_session.controls_player_position()
                    && walk_dist.is_some_and(|d| d > EVENT_WALKAWAY_YALMS);

                let mut payload = Vec::new();
                let mut resrdy_in_payload = false;

                if self_pos_seeded {
                    if let Some(announcement) = pending_in_zone.take() {
                        tracing::info!("self position seed landed after the bootstrap; claiming InZone");
                        announcement.publish(
                            &event_tx,
                            &mog,
                            current_zone_id,
                            accepted_link_diagnostics(
                                map,
                                server_last_seq,
                                sub_seq,
                                last_recv.elapsed().as_millis() as u64,
                            ),
                        );
                    }
                }

                // The same requests and order as the bootstrap sends them; one
                // datagram carries all three under one fresh ack.
                if zone_in_requests_deferred && server_seq_applied.is_some() {
                    zone_in_requests_deferred = false;
                    payload.extend(build_subpacket_gameok(sub_seq));
                    sub_seq = sub_seq.wrapping_add(1);
                    if !zone_hop && pending_event_end.is_empty() && !mog.zone_in_event_queued() {
                        payload.extend(build_subpacket_group_list_req(sub_seq));
                        sub_seq = sub_seq.wrapping_add(1);
                    } else if !zone_hop {
                        group_list_deferred = true;
                    }
                    payload.extend(build_subpacket_clistatus(sub_seq));
                    sub_seq = sub_seq.wrapping_add(1);
                    payload.extend(build_subpacket_unity_chat_setting(sub_seq, true));
                    sub_seq = sub_seq.wrapping_add(1);
                    if std::mem::take(&mut server_message_request_pending) {
                        payload.extend(build_subpacket_server_message_request(sub_seq, 0, 0));
                        sub_seq = sub_seq.wrapping_add(1);
                    }
                    tracing::info!(
                        sub_seq,
                        ack = server_last_seq,
                        "sent the deferred zone-in requests"
                    );
                }

                if enterzone_seen && !zone_transition_sent {
                    payload.extend(build_subpacket_zone_transition(sub_seq));
                    sub_seq = sub_seq.wrapping_add(1);
                    zone_transition_sent = true;
                    tracing::info!(
                        sub_seq,
                        "sent 0x011 ZONE_TRANSITION after 0x008 ENTERZONE (GAMEOK mode)"
                    );
                }

                if zone_transition_sent {
                    let hold_zone_in_event = hold_zone_in_event(
                        mog.zone_in_event.as_ref(),
                        event_end.player_driven(),
                        zone_arrival_ready,
                        &mut zone_in_hold_since,
                    );
                    if hold_zone_in_event {
                        if let Some(ev) = &mog.zone_in_event {
                            // The event mode starts at once; the script waits for the viewer.
                            cutscene.start(
                                crate::event_dialog::agent_event_id(self_char_id, ev.event_para),
                                &event_tx,
                            );
                        }
                    } else if let Some(ev) = mog.zone_in_event.take() {
                        dialog_session.set_player_position(event_transport::event_position(self_pos));
                        begin_server_event(
                            map,
                            &mut sub_seq,
                            server_last_seq,
                            current_zone_id,
                            &mut self_pos,
                            &mut dialog_session,
                            EventTrigger {
                                event_zone: ev.event_num,
                                mode: ev.event_mode,
                                text_zone: ev.event_num,
                                unique_no: self_char_id,
                                act_index: self_act_index.unwrap_or(0),
                                event_id: ev.event_para,
                                params: Vec::new(),
                                npc_name: None,
                            },
                            &event_tx,
                            &mut cutscene,
                            &mut pending_event_end,
                            &mut auto_event_end,
                            &name_cache,
                            &target_cache,
                        )
                        .await;
                    }
                    for trigger in std::mem::take(&mut mog.zone_in_triggers) {
                        let Some(trigger) = queue_event_actor_load(
                            trigger,
                            &mut dialog_session,
                            &pending_event_end,
                            self_act_index,
                            &kind_cache,
                            &mut event_actor_load,
                            &mut cutscene,
                            &event_tx,
                        ) else {
                            continue;
                        };
                        dialog_session.set_player_position(event_transport::event_position(self_pos));
                        begin_server_event(
                            map,
                            &mut sub_seq,
                            server_last_seq,
                            current_zone_id,
                            &mut self_pos,
                            &mut dialog_session,
                            trigger,
                            &event_tx,
                            &mut cutscene,
                            &mut pending_event_end,
                            &mut auto_event_end,
                            &name_cache,
                            &target_cache,
                        )
                        .await;
                    }
                }
                for (unique_no, act_index, event_num, end_para) in auto_event_end.drain(..) {
                    payload.extend(build_subpacket_event_end(
                        sub_seq,
                        unique_no,
                        act_index,
                        current_zone_id,
                        event_num,
                        end_para,
                        ffxi_proto::map::c2s::event_end_mode::END,
                    ));
                    sub_seq = sub_seq.wrapping_add(1);
                }

                // Inside the Mog House LSB spawns the Moogle NPC only in response
                // to c2s 0x01A SendResRdy (SpawnConditionalNPCs, vendor/server/src/
                // map/packets/c2s/0x01a_action.cpp std::clamp) — the 0x015 pos path
                // that spawns city NPCs early-returns when inMogHouse. Outside the
                // MH the same action pre-warms NPC/MOB/TRUST spawn lists.
                if zone_transition_sent && self_pos_seeded && !resrdy_sent {
                    if let Ok(action) = build_subpacket_action(
                        sub_seq,
                        self_char_id,
                        self_act_index.unwrap_or(0),
                        &crate::state::ActionKind::SendResRdy,
                        in_event(&dialog_session, &pending_event_end),
                    ) {
                        resrdy_sent = true;
                        resrdy_in_payload = true;
                        payload.extend(action);
                        sub_seq = sub_seq.wrapping_add(1);
                        tracing::info!("queued 0x01A SendResRdy (post zone-in spawn request)");
                    }
                }

                if let Some(flush) = flush_pending_event_end(
                    EventEndFlushInputs {
                        user_driven: event_end.player_driven(),
                        watchdog_fires,
                        walked_away,
                        tag_in_flight: dialog_session.has_pending_tag(),
                    },
                    &mut pending_event_end,
                    dialog_session.active_end(),
                    current_zone_id,
                    sub_seq,
                ) {
                    payload.extend(flush.payload);
                    sub_seq = flush.next_sub_seq;
                    for _ in 0..flush.released {
                        cutscene.end(crate::event_dialog::EventSessionExit::WatchdogReleased, &event_tx);
                        let _ = event_tx.send(AgentEvent::EventEnded);
                    }
                    if flush.clear_dialog {
                        dialog_session.clear();
                    }
                    if walked_away {
                        tracing::info!(
                            moved_yalms = walk_dist.unwrap_or(0.0),
                            "released pinned event: player walked away from dialog"
                        );
                        let _ = event_tx.send(AgentEvent::ChatLine {
                            line: ChatLine {
                                spans: Vec::new(),
                                channel: ChatChannel::System,
                                sender: "<client>".into(),
                                text: "Released the pinned event (you walked away from it)."
                                    .into(),
                                server_ts: 0,
                                relation: None,
                            },
                        });
                    } else if watchdog_fires {
                        tracing::warn!(
                            grace_secs = PENDING_EVENT_END_GRACE.as_secs(),
                            "auto-flushed pending EVENT_END (watchdog grace expired)"
                        );
                        let _ = event_tx.send(AgentEvent::Error {
                            message: format!(
                                "auto-released pinned event after {}s grace \
                                 (operator didn't /endcutscene or /release)",
                                PENDING_EVENT_END_GRACE.as_secs()
                            ),
                        });
                    }
                    pending_event_end_since = None;
                    pending_event_end_anchor = None;
                }

                if moved_during_event && !walk_warning_sent && !pending_event_end.is_empty() {
                    walk_warning_sent = true;
                    tracing::warn!(
                        moved_yalms = walk_dist.unwrap_or(0.0),
                        "player moving while a server event is pinned"
                    );
                    let _ = event_tx.send(AgentEvent::ChatLine {
                        line: ChatLine {
                            spans: Vec::new(),
                            channel: ChatChannel::System,
                            sender: "<client>".into(),
                            text: "You moved while a server event is pending; hold position for the cutscene."
                                .into(),
                            server_ts: 0,
                            relation: None,
                        },
                    });
                }

                // Deferred 0x076 GROUP_LIST_REQ (skipped at zone-in while InEvent —
                // LSB drops it there, vendor/server/src/map/packets/c2s/
                // 0x076_group_list_req.cpp PacketValidator). Fire now that the event has cleared;
                // any 0x05B this tick's flush sent precedes us in the same datagram.
                if group_list_deferred
                    && pending_event_end.is_empty()
                    && !mog.zone_in_event_queued()
                {
                    group_list_deferred = false;
                    payload.extend(build_subpacket_group_list_req(sub_seq));
                    sub_seq = sub_seq.wrapping_add(1);
                    tracing::info!("sent deferred 0x076 GROUP_LIST_REQ (zone-in party request, event cleared)");
                }

                if let Some(target) = rubber_band_target {
                    let dt = last_rubber_band_step.elapsed().as_secs_f32();
                    last_rubber_band_step = std::time::Instant::now();
                    let max_step = 5.0 * dt;
                    let (next, reached) = lerp_toward(self_pos.pos, target, max_step);
                    self_pos.pos = next;
                    if reached {
                        rubber_band_target = None;
                    }
                } else {
                    last_rubber_band_step = std::time::Instant::now();
                }

                if is_healing && last_keepalive_pos != self_pos.pos {
                    payload.extend(build_subpacket_camp(sub_seq, HealMode::Off));
                    sub_seq = sub_seq.wrapping_add(1);
                    is_healing = false;
                    tracing::info!(
                        from = format!("({:.1},{:.1},{:.1})", last_keepalive_pos.x, last_keepalive_pos.y, last_keepalive_pos.z),
                        to = format!("({:.1},{:.1},{:.1})", self_pos.pos.x, self_pos.pos.y, self_pos.pos.z),
                        "camp auto-cancel (movement detected during heal)"
                    );
                }

                let dx = self_pos.pos.x - last_emitted_pos.x;
                let dy = self_pos.pos.y - last_emitted_pos.y;
                let dz = self_pos.pos.z - last_emitted_pos.z;
                let pos_delta = (dx * dx + dy * dy + dz * dz).sqrt();
                // Hold the position back until the zone is actually in (0x008
                // ENTERZONE seen). Firing it on the first keepalive after the
                // LOGIN seed lands would write the client's own position back to
                // the server mid-login, and the server persists that to the DB —
                // clobbering whatever the operator set before the load.
                // A participant load sends one request per period, and those
                // requests take the place of the periodic datagram.
                let keepalive_due = event_actor_load.is_none()
                    && send_cadence.due(std::time::Instant::now());
                let include_pos = enterzone_seen
                    && self_pos_seeded
                    && (last_move_emission.is_none()
                        || should_emit_pos(pos_delta, keepalive_due));
                if include_pos {
                    if let Some(pos) = build_subpacket_pos(
                        sub_seq,
                        self_pos.pos.x,
                        self_pos.pos.y,
                        self_pos.pos.z,
                        self_pos.heading,
                        cursor_target_index,
                    ) {
                        payload.extend(pos);
                        sub_seq = sub_seq.wrapping_add(1);
                        last_keepalive_pos = self_pos.pos;
                        last_emitted_pos = self_pos.pos;
                        last_move_emission = Some(std::time::Instant::now());
                    }
                }

                let key_item_updates = if enterzone_seen && self_pos_seeded && pending_maprect.is_none() {
                    pending_key_items_seen.prepare(
                        &mog.key_item_tables,
                        in_event(&dialog_session, &pending_event_end),
                        self_act_index,
                    )
                } else {
                    Vec::new()
                };
                for update in &key_item_updates {
                    payload.extend(build_subpacket_scenario_item(
                        sub_seq,
                        pending_key_items_seen.character_id,
                        update.act_index,
                        update.table_index,
                        &update.look_flags,
                    ));
                    sub_seq = sub_seq.wrapping_add(1);
                }

                if !payload.is_empty() {
                    match map.send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq).await {
                        Ok(()) => {
                            send_cadence.sent(std::time::Instant::now(), map.unacked_datagrams());
                            for update in key_item_updates {
                                tracing::debug!(table_index = update.table_index, "key-item mark-seen sent");
                                let event = pending_key_items_seen.commit(update, &mut mog.key_item_tables);
                                let _ = event_tx.send(event);
                            }
                            if resrdy_in_payload {
                                log_action_sent(
                                    self_char_id,
                                    self_act_index.unwrap_or(0),
                                    &crate::state::ActionKind::SendResRdy,
                                );
                            }
                            if keepalive_send_failing {
                                keepalive_send_failing = false;
                                tracing::info!("keepalive send recovered");
                            }
                        }
                        // A failed keepalive send (link down) must NOT tear the session
                        // down: retail holds the connection and decays the network-health
                        // % while no packets flow, disconnecting only at the silence
                        // timeout below. Hold and let last_recv age drive the decay.
                        Err(e) => {
                            if !keepalive_send_failing {
                                keepalive_send_failing = true;
                                tracing::warn!(error = %e, "keepalive send failing (link down?); holding until silence timeout");
                            }
                        }
                    }
                }
            }
            res = tokio::time::timeout(std::time::Duration::from_millis(50), map.recv_decrypted()) => {
                if let Ok(Ok(buf)) = res {
                    last_recv = std::time::Instant::now();
                    let header = framing::Header::read(&buf[..framing::FFXI_HEADER_SIZE]);

                    server_last_seq = header.id_and_size;

                    if !is_fresh_bundle(server_seq_applied, server_last_seq) {
                        continue;
                    }
                    server_seq_applied = Some(server_last_seq);
                    let buf = inbound_injection.splice_into(buf);
                    let mut zone_message_tail: Vec<(u16, Vec<u8>)> = Vec::new();
                    for sub in framing::walk_sub_packets(&buf[framing::FFXI_HEADER_SIZE..]).flatten() {
                        let Some(body) = cutscene.actors().entity_update(&sub, &target_cache) else {
                            continue;
                        };
                        let sub = framing::SubPacket {data: &body, ..sub};
                        if sub.opcode == ffxi_proto::map::s2c::LOGOUT {
                            if let Ok(logout) = decode::ServerLogout::decode(sub.data) {
                                if logout.is_zone_change() {
                                    let new_addr = parse_logout_addr(&logout, map.server_addr());
                                    cutscene.end(
                                        crate::event_dialog::EventSessionExit::ZoneChanged,
                                        &event_tx,
                                    );
                                    let _ = event_tx.send(AgentEvent::ZoneChanged {
                                        from: None,
                                        to: kuluu_snapshot::ZONE_UNKNOWN,
                                        myroom: None,
                                        mog_zone_flag: false,
                                    });
                                    reconnect_addr = Some(new_addr);

                                    // The crossing is answered; the watchdog must not
                                    // fire while the reconnect is pending.
                                    reconnect_via_zoneline =
                                        pending_maprect.take().map(|(_, line_id)| line_id);
                                } else {
                                    let flavor = if last_reqlogout_shutdown {
                                        "server shutdown"
                                    } else {
                                        "server logout"
                                    };
                                    let _ = event_tx.send(AgentEvent::Disconnected {
                                        reason: format!("{flavor} state={}", logout.logout_state),
                                    });
                                    terminal_disconnect = true;
                                }
                            } else {
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: "could not decode 0x00B LOGOUT".into(),
                                });
                                terminal_disconnect = true;
                            }
                        } else {

                            if !zone_transition_sent
                                && sub.opcode == ffxi_proto::map::s2c::ENTERZONE
                            {
                                enterzone_seen = true;
                            }

                            if sub.opcode == ffxi_proto::map::s2c::OPENMOGMENU {
                                // Server events own the dialog surface; LSB also
                                // blocks 0x05E/0x100 while InEvent.
                                if dialog_session.active_end().is_none() {
                                    local_menu.set_house(
                                        kuluu_snapshot::mog_house_is_home(Some(current_zone_id), mog.nation),
                                        mog.house_open,
                                    );
                                    let dialog = local_menu
                                        .open_mog_menu(mog.job_info);
                                    let _ = event_tx.send(AgentEvent::EventDialog { dialog });
                                }
                                continue;
                            }

                            event_transport::receive(&mut dialog_session, &mut cutscene, &sub, self_char_id, self_pos);

                            if event_transport::server_ack_matches(&mut dialog_session, &sub)
                            {
                                let Some(_) = dialog_session.active_end() else {
                                    continue;
                                };
                                let Some(step) = event_transport::prepare(
                                    &mut dialog_session, event_transport::Drive::ServerAck,
                                    current_zone_id, &pending_event_end, &mut sub_seq,
                                    &mut self_pos, &event_tx,
                                ) else { continue; };
                                let (advance, cues, dialogs) = match step
                                    .send(map, server_last_seq, &mut dialog_session, &mut pending_event_end)
                                    .await
                                {
                                    Ok(outcome) => outcome,
                                    Err(error) => {
                                        tracing::warn!(%error, "event acknowledgement send failed");
                                        continue;
                                    }
                                };
                                for cue in cues {
                                    cutscene.push(cue, &event_tx);
                                }
                                publish_event_dialogs(dialogs, &event_tx, &cutscene, &target_cache, &name_cache, dialog_session.item_wording());
                                if dialog_session.take_frame_closed() {
                                    let _ = event_tx.send(AgentEvent::DialogDismissed);
                                }
                                match advance {
                                    crate::event_dialog::Advance::Frame(mut dialog) => {
                                        attribute_event_speaker(&mut dialog, &cutscene, &target_cache, &name_cache);
                                        emit_event_speech_to_chat(&event_tx, &dialog, dialog_session.item_wording());
                                        let _ = event_tx.send(AgentEvent::EventDialog { dialog: *dialog });
                                    }
                                    crate::event_dialog::Advance::Ended { error, .. } => {
                                        event_transport::finish_server_ack(error, &mut cutscene, &event_tx);
                                    }
                                    crate::event_dialog::Advance::Waiting => {}
                                }
                            }

                            if sub.opcode == ffxi_proto::map::s2c::PBX_RESULT {
                                match decode::PbxResult::decode(sub.data) {
                                    Ok(r) => {
                                        // A Query reply settles only the in-flight,
                                        // still-wanted name (kuluu-next-2b4).
                                        let mut answered = None;
                                        if r.command == ffxi_proto::map::pbx::command::QUERY {
                                            use crate::delivery_box::RecipientReply;
                                            match recipient_lookup.on_reply(&r, std::time::Instant::now()) {
                                                RecipientReply::Current(name) => answered = Some(name),
                                                RecipientReply::Superseded { next } => {
                                                    send_recipient_query(
                                                        map,
                                                        &mut recipient_lookup,
                                                        next,
                                                        &mut sub_seq,
                                                        server_last_seq,
                                                        &event_tx,
                                                    )
                                                    .await;
                                                    continue;
                                                }
                                                RecipientReply::Stray | RecipientReply::Interim => continue,
                                            }
                                        }
                                        let out = dbox.on_result(&r);
                                        // Settle a pending recipient Query: an OK
                                        // check locks the name into the Send panel
                                        // (re-rendered with slots activated); a miss
                                        // drops it (dbox already emits the notice).
                                        for (_, update) in &out.updates {
                                            if let crate::state::DeliveryBoxUpdate::RecipientCheck {
                                                ok,
                                                ..
                                            } = update
                                            {
                                                if let Some(name) = answered.take() {
                                                    // Authoritative locked recipient the
                                                    // session injects into Set (so neither
                                                    // viewer nor relay must re-send it).
                                                    locked_recipient =
                                                        ok.then(|| name.clone());
                                                    // Legacy DialogState re-render only for
                                                    // the old menu-driven path; the dedicated
                                                    // screen reads recipient from the snapshot.
                                                    if dbox.menu_driven() {
                                                        let dialog = if *ok {
                                                            local_menu.set_recipient(Some(name))
                                                        } else {
                                                            local_menu.set_recipient(None)
                                                        };
                                                        if let Some(dialog) = dialog {
                                                            let _ = event_tx.send(
                                                                AgentEvent::EventDialog { dialog },
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        for (box_no, update) in out.updates {
                                            let _ = event_tx.send(
                                                AgentEvent::DeliveryBoxUpdated { box_no, update },
                                            );
                                        }
                                        for text in out.notices {
                                            let _ = event_tx.send(AgentEvent::ChatLine {
                                                line: ChatLine {
                                                    spans: Vec::new(),
                                                    channel: ChatChannel::System,
                                                    sender: "<client>".into(),
                                                    // The reference prints these lines bare.
                                                    text,
                                                    server_ts: 0,
                                                    relation: None,
                                                },
                                            });
                                        }
                                        for parcel in &out.parcel_lines {
                                            let lines = sysmes_resolver
                                                .parcel_line(parcel)
                                                .unwrap_or_else(|| {
                                                    vec![ChatLine::plain(
                                                        ChatChannel::System,
                                                        "<client>",
                                                        parcel.fallback_text(),
                                                    )]
                                                });
                                            for line in lines {
                                                let _ =
                                                    event_tx.send(AgentEvent::ChatLine { line });
                                            }
                                        }
                                        for op in &out.sends {
                                            send_pbx(
                                                map,
                                                op,
                                                &mut sub_seq,
                                                server_last_seq,
                                                &event_tx,
                                            )
                                            .await;
                                        }
                                        if out.settled
                                            && dbox.open().is_none()
                                            && !dbox.reopening()
                                        {
                                            if let Some(dialog) = local_menu.resume() {
                                                let _ = event_tx
                                                    .send(AgentEvent::EventDialog { dialog });
                                            }
                                        }
                                    }
                                    Err(e) => {
                                        tracing::warn!(error = ?e, "could not decode 0x04B PBX_RESULT");
                                    }
                                }
                                continue;
                            }

                            if sub.opcode == ffxi_proto::map::s2c::FRAGMENTS {
                                use crate::server_message::FragmentOutcome;
                                match server_message.on_fragment(sub.data) {
                                    FragmentOutcome::Ignored => {}
                                    FragmentOutcome::Request { timestamp, offset } => {
                                        let payload = build_subpacket_server_message_request(
                                            sub_seq, timestamp, offset,
                                        );
                                        sub_seq = sub_seq.wrapping_add(1);
                                        if let Err(e) = map
                                            .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                            .await
                                        {
                                            tracing::warn!(error = %e, "server message request send failed");
                                        }
                                    }
                                    FragmentOutcome::Complete(message) => {
                                        let text = decode_chat_text(&message, &autotranslate_names);
                                        for line in text.lines() {
                                            let _ = event_tx.send(AgentEvent::ChatLine {
                                                line: ChatLine::plain(
                                                    ChatChannel::ServerMessage,
                                                    "",
                                                    line,
                                                ),
                                            });
                                        }
                                    }
                                }
                                continue;
                            }

                            if sub.opcode == ffxi_proto::map::s2c::AUC {
                                match decode::Auction::decode(sub.data) {
                                    Ok(a) => {
                                        let out = auction.on_packet(&a);
                                        for ev in out.events {
                                            let _ = event_tx.send(ev);
                                        }
                                        if out.send_work_check {
                                            let payload = build_subpacket_auc_work_check(sub_seq);
                                            sub_seq = sub_seq.wrapping_add(1);
                                            if let Err(e) = map
                                                .send_encrypted(&payload, datagram_header_id(sub_seq), server_last_seq)
                                                .await
                                            {
                                                tracing::warn!(error = %e, "auc work_check send failed");
                                            }
                                        }
                                    }
                                    Err(e) => warn_decode_err(sub.opcode, e),
                                }
                                continue;
                            }

                            // The TALKNUM family resolves against the zone
                            // dialog DAT that dialog_session owns, so it can't
                            // live in handle_sub_packet.
                            if ZONE_MESSAGE_OPCODES.contains(&sub.opcode) {
                                zone_message_tail.push((sub.opcode, sub.data.to_vec()));
                                continue;
                            }

                            // Event triggers (0x32/0x33/0x34) route through the
                            // event VM, never the legacy raw dialog.
                            if matches!(
                                sub.opcode,
                                ffxi_proto::map::s2c::EVENT
                                    | ffxi_proto::map::s2c::EVENTSTR
                                    | ffxi_proto::map::s2c::EVENTNUM
                            ) {
                                if let Some(trigger) =
                                    named_event_trigger(&sub, &name_cache, &mut npc_name_resolver)
                                {
                                    dialog_session.set_start_strings(event_start_strings(&sub));
                                    let Some(trigger) = queue_event_actor_load(
                                        trigger,
                                        &mut dialog_session,
                                        &pending_event_end,
                                        self_act_index,
                                        &kind_cache,
                                        &mut event_actor_load,
                                        &mut cutscene,
                                        &event_tx,
                                    ) else {
                                        continue;
                                    };
                                    dialog_session.set_player_position(event_transport::event_position(self_pos));
                                    begin_server_event(
                                        map,
                                        &mut sub_seq,
                                        server_last_seq,
                                        current_zone_id,
                            &mut self_pos,
                                        &mut dialog_session,
                                        trigger,
                                        &event_tx,
                                        &mut cutscene,
                                        &mut pending_event_end,
                                        &mut auto_event_end,
                                        &name_cache,
                                        &target_cache,
                                    )
                                    .await;
                                    continue;
                                }
                            }

                            // s2c PENDINGNUM writes the event VM's Work_Zone loop
                            // conditions from index 2; it must land before the next
                            // step even while a tag is held (research/XiPackets/
                            // world/server/0x005C GP_SERV_PENDINGNUM).
                            if sub.opcode == ffxi_proto::map::s2c::PENDINGNUM {
                                match decode::PendingNum::decode(sub.data) {
                                    Ok(p) => dialog_session.apply_pending_num(&p.num),
                                    Err(e) => warn_decode_err(sub.opcode, e),
                                }
                                continue;
                            }

                            // s2c PENDINGSTR copies four 16-byte strings into
                            // PTR_EventStrings, the table the event VM's 0xB4
                            // case 1 reads; it must land before the next step even
                            // while a tag is held, like PENDINGNUM above
                            // (research/XiPackets/world/server/0x005D).
                            if sub.opcode == ffxi_proto::map::s2c::PENDINGSTR {
                                match decode::PendingStr::decode(sub.data) {
                                    Ok(p) => dialog_session.apply_pending_str(&p.strings),
                                    Err(e) => warn_decode_err(sub.opcode, e),
                                }
                                continue;
                            }

                            // Keep the LOC_INVENTORY mirror for the delivery-box
                            // item picker current (category 0; index 0 is Gil).
                            if sub.opcode == ffxi_proto::map::s2c::ITEM_LIST {
                                if let Ok(l) = decode::ItemList::decode(sub.data) {
                                    if l.category == 0 {
                                        if l.item_no == 0 || l.quantity == 0 {
                                            inv_mirror.remove(&l.index);
                                        } else {
                                            inv_mirror.insert(
                                                l.index,
                                                (l.item_no, l.quantity, l.lock_flg != 0),
                                            );
                                        }
                                    }
                                }
                            } else if sub.opcode == ffxi_proto::map::s2c::ITEM_ATTR {
                                if let Ok(a) = decode::ItemAttr::decode(sub.data) {
                                    if a.category == 0 {
                                        if a.item_no == 0 || a.quantity == 0 {
                                            inv_mirror.remove(&a.index);
                                        } else {
                                            inv_mirror.insert(
                                                a.index,
                                                (a.item_no, a.quantity, a.lock_flg != 0),
                                            );
                                        }
                                    }
                                }
                            } else if sub.opcode == ffxi_proto::map::s2c::ITEM_NUM {
                                if let Ok(n) = decode::ItemNum::decode(sub.data) {
                                    if n.category == 0 {
                                        if n.quantity == 0 {
                                            inv_mirror.remove(&n.index);
                                        } else if let Some(e) = inv_mirror.get_mut(&n.index) {
                                            e.1 = n.quantity;
                                            e.2 = n.lock_flg != 0;
                                        }
                                    }
                                }
                            }

                            if sub.opcode == ffxi_proto::map::s2c::LOGIN
                                && decode::ServerLogin::decode(sub.data).is_ok()
                            {
                                cursor_target_index = 0;
                            }
                            if is_zone_change_denial(&sub) {
                                pending_maprect = None;
                                let _ = event_tx.send(AgentEvent::ZoneLineRefused);
                            }
                            let prev_self_pos = self_pos.pos;
                            handle_sub_packet(
                                &sub,
                                &event_tx,
                                &mut pending_event_end,
                                &mut cutscene,
                                self_char_id,
                                &character_name,
                                &mut self_act_index,
                                &mut name_cache,
                                &mut target_cache,
                                &mut kind_cache,
                                &mut claim_cache,
                                &mut name_miss_dedup,
                                &mut current_zone_id,
                                &mut self_pos,
                                &mut self_pos_seeded,
                                &mut npc_name_resolver,
                                &mut emote_text_resolver,
                                &autotranslate_names,
                                &mut sysmes_resolver,
                                &mut mes_basic_resolver,
                                &mut treasure_pool,
                                &mut self_in_mog_house,
                                &mut mog,
                                &mut shop_session,
                                &mut spell_recasts,
                                None,
                                chat_receipts,
                                &mut blue_magic_receipts,
                                &mut vana_clock,
                            );

                            // The server sends 0x0E1 only in answer to c2s 0x078,
                            // so each nonzero party id answers a Member List request.
                            if sub.opcode == ffxi_proto::map::s2c::GROUP_CHECKID {
                                if let Ok(id) = decode::GroupCheckId::decode(sub.data) {
                                    if id.group_id != 0 {
                                        spawn_party_list(
                                            &event_tx,
                                            search_endpoint.clone(),
                                            id.group_id,
                                        );
                                    }
                                }
                            }

                            if sub.opcode == ffxi_proto::map::s2c::BATTLE_MESSAGE {
                                release_refused_cast(self_char_id, sub.data, &mut cast_in_flight);
                                if let Some(bytes) = sub.data.get(8..12) {
                                    dialog_session.note_basic_message_param(i32::from_le_bytes(
                                        bytes.try_into().unwrap(),
                                    ));
                                }
                            }

                            if sub.opcode == ffxi_proto::map::s2c::BATTLE2 {
                                if let Some(h) = decode_battle2_header(sub.data) {
                                    apply_self_battle2_to_cast(
                                        self_char_id,
                                        &h,
                                        &mut cast_in_flight,
                                        &event_tx,
                                    );
                                }
                            }

                            if sub.opcode == ffxi_proto::map::s2c::CHAR_PC {
                                if let Ok(head) = decode::PosHead::decode(sub.data) {
                                    if head.unique_no == self_char_id {
                                        let server_pos = self_pos.pos;
                                        let refuse_snap = self_pos_seeded
                                            && std::time::Instant::now() < zone_in_settle_until;
                                        match reconcile_self_pos(prev_self_pos, server_pos, refuse_snap) {
                                            SelfPosReconcile::KeepLocal => {

                                                self_pos.pos = prev_self_pos;
                                                rubber_band_target = None;
                                            }
                                            SelfPosReconcile::Rubberband { target } => {

                                                self_pos.pos = prev_self_pos;
                                                rubber_band_target = Some(target);
                                                last_rubber_band_step =
                                                    std::time::Instant::now();
                                                tracing::debug!(
                                                    from = format!(
                                                        "({:.1},{:.1},{:.1})",
                                                        prev_self_pos.x,
                                                        prev_self_pos.y,
                                                        prev_self_pos.z,
                                                    ),
                                                    to = format!(
                                                        "({:.1},{:.1},{:.1})",
                                                        target.x, target.y, target.z,
                                                    ),
                                                    "rubber-band self pos toward server",
                                                );
                                            }
                                            SelfPosReconcile::Snap => {

                                                rubber_band_target = None;
                                                tracing::info!(
                                                    to = format!(
                                                        "({:.1},{:.1},{:.1})",
                                                        server_pos.x,
                                                        server_pos.y,
                                                        server_pos.z,
                                                    ),
                                                    "snap self pos to server (>10 yalm delta)",
                                                );
                                            }
                                        }
                                    }
                                }
                            }

                            track_config_word(sub.opcode, sub.data, &mut config_flags);
                            track_self_race(sub.opcode, sub.data, &mut self_race);
                            if let Some(race) = self_race {
                                dialog_session.set_player_race(race);
                            }

                            if sub.opcode == ffxi_proto::map::s2c::CHAR_PC {
                                if let Ok(head) = decode::PosHead::decode(sub.data) {
                                    let send_flag = sub.data.get(6).copied().unwrap_or(0);
                                    if head.unique_no == self_char_id && (send_flag & UPDATE_HP) != 0 {
                                        let server_healing =
                                            head.server_status == decode::animation::HEALING;
                                        if is_healing != server_healing {
                                            tracing::info!(
                                                was = is_healing,
                                                now = server_healing,
                                                animation = head.server_status,
                                                "heal state synced from CHAR_PC"
                                            );
                                            // Stand-up drops the LEAVEGAME effect
                                            // server-side with no 0x053 cancel packet, so a
                                            // heal→walk transition is the client-visible
                                            // "logout/shutdown cancelled" signal.
                                            // vendor/server/src/map/packets/s2c/0x053_systemmes.cpp
                                            if !server_healing {
                                                let _ =
                                                    event_tx.send(AgentEvent::LogoutCountdownCancelled);
                                            }
                                            is_healing = server_healing;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // The reference logs the datagram's zone-text lines (0x02A family) after its
                    // chat lines: a GM `!addkeyitem` answers 0x02A "Obtained key item" then 0x017
                    // chat, and the log shows the GM text first. Only the log line moves; every
                    // other packet in the datagram applies in arrival order.
                    for (opcode, body) in zone_message_tail {
                        emit_zone_message_chat(
                            opcode,
                            &body,
                            &mut dialog_session,
                            current_zone_id,
                            &name_cache,
                            &event_tx,
                        );
                    }
                    sysmes_resolver.release_held(&event_tx);
                } else if let Ok(Err(e)) = res {
                    // The whole datagram is dropped; no partial bundle reaches semantic state.
                    tracing::warn!(error = %e, "discarding malformed map datagram");
                }
            }
        }

        if reconnect_addr.is_some() || terminal_disconnect {
            break;
        }

        if last_recv.elapsed() > crate::net_health::MAP_SILENCE_TIMEOUT {
            let reason = if map.login_answered() {
                "no server packets for 60s"
            } else {
                "no login reply from the map server for 60s"
            };
            let _ = event_tx.send(AgentEvent::Disconnected {
                reason: reason.into(),
            });
            break;
        }
    }

    // The map session outlives no cutscene: the next one starts with a fresh
    // `CutsceneScope`, so anything still held has to be released here or it
    // would never be (an event body that locked the camera and never issued
    // 0x46 case 0 is the common case, not the exception).
    cutscene.end(
        crate::event_dialog::EventSessionExit::Disconnected,
        &event_tx,
    );

    if let Some(addr) = reconnect_addr {
        Ok(MapOutcome::Reconnect {
            new_addr: addr,
            via_zoneline: reconnect_via_zoneline,
        })
    } else {
        Ok(MapOutcome::Disconnected)
    }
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
            let pet_ownership = (s.self_pet_targid, s.entity_masters.len());
            let changed = s.apply_event(&event);
            if let Some(receipts) = receipts.as_mut() {
                receipts.observe(&event, s, entry.context_epoch);
            }
            if changed {
                // Self removal can clear scalar receipts and readiness, which an entity delta cannot represent.
                let other_changed = !entity_only
                    || pet_ownership != (s.self_pet_targid, s.entity_masters.len())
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

/// One TALKNUM-family message flattened to what rendering a chat line needs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ZoneMessage {
    message_index: u16,
    /// The attributed speaker, already resolved against the hide-name flag —
    /// `None` when retail would print the line unattributed.
    speaker: Option<String>,
    /// The name the dialog string's text params (`{ChocoboName:N}`) resolve
    /// to — the angler on LSB's catch broadcasts. Kept apart from `speaker`:
    /// LSB's fishing constructor sets the hide-name flag precisely because the
    /// dialog string embeds this name itself.
    actor: Option<String>,
    nums: Vec<i32>,
}

/// The log mode of a zone message packet whose dialog entry carries none.
const ZONE_MESSAGE_DEFAULT_LOG_MODE: u8 = 142;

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
        }),
        s2c::TALKNUMWORK2 => decode::TalkNumWork2::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: (!t.hide_name()).then(|| t.actor_name()).flatten(),
            actor: t.actor_name(),
            // Retail addresses both parameter banks through one index space.
            nums: t.num1.iter().chain(t.num2.iter()).copied().collect(),
        }),
        s2c::TALKNUMNAME => decode::TalkNumName::decode(body).map(|t| ZoneMessage {
            message_index: t.message_index(),
            speaker: (!t.hide_name()).then(|| t.actor_name()).flatten(),
            actor: t.actor_name(),
            nums: Vec::new(),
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
            // A fishing line keeps the system channel: its reference colour
            // is not observed.
            let mut zone_channel = ChatChannel::System;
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
                            // An 0x02A line whose entry names no mode logs as mode 142
                            // in the reference (Moogle lease lines, shop greeting,
                            // Signet receipt; artifacts/parity-survey-61fc g5, g8).
                            let default_mode = (opcode == ffxi_proto::map::s2c::TALKNUMWORK)
                                .then_some(ZONE_MESSAGE_DEFAULT_LOG_MODE);
                            zone_channel = ChatChannel::GameMessage {
                                log_mode: log_mode.or(default_mode),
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
            let _ = event_tx.send(AgentEvent::ChatLine {
                line: zone_message_chat_line(
                    &msg,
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

/// Render a TALKNUM-family message as a chat line: the zone dialog DAT entry at
/// `message_index` with the packet's params substituted ({Num:N}, {KeyItem:N},
/// {Item:N}). Degrades to a placeholder on the debug channel when no entry
/// resolves. The player log hides that channel; the developer HUD shows it.
fn zone_message_chat_line(
    msg: &ZoneMessage,
    zone_text: Option<String>,
    speakerless_channel: ChatChannel,
    player: &crate::event_dialog::DialogPlayer,
    items: &crate::event_dialog::ItemWording,
) -> ChatLine {
    let speaker = msg.speaker.clone();
    let channel = if speaker.is_some() {
        ChatChannel::Say
    } else {
        speakerless_channel
    };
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
        };
    };

    // Item names stay their own span so the HUD can colour them apart, the way
    // retail does for every line that substitutes one — the fished-up catch
    // included (`.agents/skills/retail-observe/references/treasure-pool-chat.md`).
    let substituted = crate::event_dialog::substitute_nums(
        crate::event_dialog::substitute_text_params(
            crate::event_dialog::substitute_names(
                crate::event_dialog::substitute_line_string(
                    ffxi_event::clean_display(&raw, &msg.nums),
                    msg.actor.as_deref(),
                ),
                player,
                speaker.as_deref(),
            ),
            msg.actor.as_deref(),
        ),
        &msg.nums,
    );
    let spans: Vec<crate::state::ChatSpan> =
        crate::event_dialog::spanned_entity_names(&substituted, &msg.nums, items)
            .into_iter()
            .map(|s| crate::state::ChatSpan {
                text: s.text,
                kind: match s.kind {
                    ffxi_dat::sysmes::SpanKind::Text => crate::state::ChatSpanKind::Text,
                    ffxi_dat::sysmes::SpanKind::Item => crate::state::ChatSpanKind::Item,
                    ffxi_dat::sysmes::SpanKind::KeyItem => crate::state::ChatSpanKind::KeyItem,
                },
            })
            .collect();

    ChatLine {
        sender: speaker.unwrap_or_default(),
        ..ChatLine::spanned(channel, spans)
    }
}

fn build_system_message_line(m: decode::SystemMessage) -> ChatLine {
    let text = match ffxi_vocab::msg_system::lookup(m.message_id) {
        Some(raw) => substitute_system_placeholders(raw, m.para, m.para2),
        None => format!("[system] msg #{} para={},{}", m.message_id, m.para, m.para2),
    };
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::System,
        sender: "<server>".into(),
        text,
        server_ts: 0,
        relation: None,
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

/// The actor id and message number of a 0x029 or 0x02D body.
fn battle_message_number(data: &[u8]) -> Option<(u32, u16)> {
    let actor = u32::from_le_bytes(data.get(0..4)?.try_into().ok()?);
    let message = u16::from_le_bytes(data.get(20..22)?.try_into().ok()?);
    (data.len() >= 24).then_some((actor, message))
}

fn battle_message_audio_event(data: &[u8], is_029: bool) -> Option<AgentEvent> {
    if data.len() < 24 {
        return None;
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let (data1, data2) = if is_029 {
        (
            u32::from_le_bytes(data[8..12].try_into().unwrap()),
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
        )
    } else {
        (
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
            u32::from_le_bytes(data[16..20].try_into().unwrap()),
        )
    };
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
    match message_num {
        level_up_hold::LEVEL_UP_MESSAGE => Some(AgentEvent::LevelUp { player_id: cas_id }),
        53 => Some(AgentEvent::SkillLevelUp {
            skill_id: data1 as u16,
            level: data2,
        }),
        _ => None,
    }
}

// vendor/server/src/map/enums/msg_basic.h MsgBasic: the answers
// vendor/server/src/map/ai/controllers/player_controller.cpp
// CPlayerController::Engage and entities/char_entity.cpp
// CCharEntity::applyTargetRestrictions give a 0x01A Attack in place of the
// 0x058 accept. pub(crate) so the reactor tests name them.
pub(crate) const MSG_BASIC_ALREADY_CLAIMED: u16 = 12;
pub(crate) const MSG_BASIC_TOO_FAR_AWAY: u16 = 78;
pub(crate) const MSG_BASIC_WAIT_LONGER: u16 = 94;
pub(crate) const MSG_BASIC_CANNOT_ON_THAT_TARGET: u16 = 155;
pub(crate) const MSG_BASIC_CANNOT_ATTACK_TARGET: u16 = 446;
const ENGAGE_REFUSAL_IDS: [u16; 5] = [
    MSG_BASIC_ALREADY_CLAIMED,
    MSG_BASIC_TOO_FAR_AWAY,
    MSG_BASIC_WAIT_LONGER,
    MSG_BASIC_CANNOT_ON_THAT_TARGET,
    MSG_BASIC_CANNOT_ATTACK_TARGET,
];

/// A 0x029 from CPlayerController::Engage carries cas = self; the refusal
/// events of other casters are theirs, not ours.
fn emit_engage_refusal_event(data: &[u8], self_char_id: u32, event_tx: &EventSender) {
    if data.len() < 24 {
        return;
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
    if cas_id == self_char_id && ENGAGE_REFUSAL_IDS.contains(&message_num) {
        let _ = event_tx.send(AgentEvent::EngageRefused { message_num });
    }
}

// vendor/server/src/map/enums/msg_basic.h MsgBasic — the ids whose client text reports a
// refused action (the engage refusals "Unable to see <target>." / "<target> is out of
// range.", plus the spell/item/pet refusal family). The Battle tab is display-hidden by
// default, so a refused action whose only feedback parks there reads as nothing happened;
// these route to the main log instead.
const BATTLE_REJECTION_IDS: &[u16] = &[
    4, 5, 12, 16, 18, 22, 34, 35, 36, 39, 40, 47, 49, 56, 62, 71, 76, 78, 87, 88, 89, 92, 94, 155,
    190, 191, 192, 199, 210, 215, 216, 217, 218, 235, 307, 313, 315, 316, 328, 337, 339, 347, 356,
    428, 429, 445, 446, 512, 574, 575, 660, 661, 662, 665, 666, 700, 717, 742, 745, 773,
];

fn battle_line_channel(message_num: u16) -> ChatChannel {
    if BATTLE_REJECTION_IDS.contains(&message_num) {
        ChatChannel::System
    } else {
        ChatChannel::Battle
    }
}

/// The lines of one battle message packet, each on the log mode the player
/// `self_id` sees it under.
fn decode_battle_message(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    is_029: bool,
    mes_basic: Option<&MesBasicTables>,
    self_id: u32,
    party: &PartyRoster,
) -> Vec<ChatLine> {
    let mut lines = decode_battle_message_lines(data, name_cache, kind_cache, is_029, mes_basic);
    if data.len() >= 24 {
        let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
        let tar_id = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());
        tracing::debug!(
            target: "kuluu_session::battle_message",
            message_num,
            cas_id,
            tar_id,
            is_029,
            lines = lines.len(),
        );
        if lines.is_empty() && message_num != MSG_TRUST_PARTY {
            record_unrendered_battle_message(message_num);
        }
        battle_log_mode::classify(
            &mut lines,
            message_num,
            cas_id,
            tar_id,
            self_id,
            party,
            entity_kind(cas_id, kind_cache),
        );
    }
    lines
}

/// Battle messages that produced no log line, counted for diagnostics. The
/// baseline log prints nothing for them rather than an invented line.
static UNRENDERED_BATTLE_MESSAGES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// How many battle messages this process received but could not render.
pub fn unrendered_battle_message_count() -> u64 {
    UNRENDERED_BATTLE_MESSAGES.load(std::sync::atomic::Ordering::Relaxed)
}

fn record_unrendered_battle_message(message_num: u16) {
    let total = UNRENDERED_BATTLE_MESSAGES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    tracing::warn!(
        target: "kuluu_session::battle_message",
        message_num,
        total,
        "battle message has no text in the install table or fallback; nothing logged"
    );
}

fn decode_battle_message_lines(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    is_029: bool,
    mes_basic: Option<&MesBasicTables>,
) -> Vec<ChatLine> {
    if data.len() < 24 {
        return Vec::new();
    }
    let cas_id = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let tar_id = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let (data1, data2) = if is_029 {
        (
            u32::from_le_bytes(data[8..12].try_into().unwrap()),
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
        )
    } else {
        (
            u32::from_le_bytes(data[12..16].try_into().unwrap()),
            u32::from_le_bytes(data[16..20].try_into().unwrap()),
        )
    };
    let message_num = u16::from_le_bytes(data[20..22].try_into().unwrap());

    let cas_name = name_for_id(cas_id, name_cache);
    let tar_name = name_for_id(tar_id, name_cache);
    let cas_articleless = battle_name_is_articleless(cas_id, &cas_name, kind_cache);
    let tar_articleless = battle_name_is_articleless(tar_id, &tar_name, kind_cache);
    let sender = if subject_is_tar(message_num) {
        tar_name.clone()
    } else {
        cas_name.clone()
    };
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = data1 as i64;
    numbers[MES_PARAM_MAIN_VALUE] = data2 as i64;
    if is_check_message(message_num) {
        if let Some(lines) = compose_mes_basic(
            mes_basic,
            message_num,
            &cas_name,
            &tar_name,
            cas_articleless,
            tar_articleless,
            numbers,
            &cas_name,
        ) {
            return lines;
        }
    }
    if let Some(text) = synth_check_line(message_num, data1, data2, &cas_name, &tar_name) {
        return vec![ChatLine {
            spans: Vec::new(),
            channel: battle_line_channel(message_num),
            sender: cas_name,
            text,
            server_ts: 0,
            relation: None,
        }];
    }

    if message_num == MSG_TRUST_PARTY {
        return trust_party_lines(mes_basic, &cas_name, data1);
    }

    // Both message packets carry their two data words in the parameter slots the
    // entry addresses as 0 and 1
    // (vendor/server/src/map/packets/s2c/0x029_battle_message.h
    // GP_SERV_COMMAND_BATTLE_MESSAGE Data,
    // vendor/server/src/map/packets/s2c/0x02d_battle_message2.h
    // GP_SERV_COMMAND_BATTLE_MESSAGE2 Data).
    if let Some(lines) = compose_mes_basic(
        mes_basic,
        message_num,
        &cas_name,
        &tar_name,
        cas_articleless,
        tar_articleless,
        numbers,
        &sender,
    ) {
        return lines;
    }

    let Some(raw) = fallback_template(message_num) else {
        return Vec::new();
    };
    let text = substitute_battle_placeholders(
        &raw,
        &cas_name,
        &tar_name,
        cas_articleless,
        tar_articleless,
        data1,
        data2,
        message_num,
        None,
    );
    vec![ChatLine {
        spans: Vec::new(),
        channel: battle_line_channel(message_num),
        sender,
        text,
        server_ts: 0,
        relation: None,
    }]
}

struct BattleBitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BattleBitReader<'a> {
    fn new(data: &'a [u8], start_bit: usize) -> Self {
        Self {
            data,
            pos: start_bit,
        }
    }

    fn read(&mut self, bits: u32) -> Option<u64> {
        debug_assert!(bits <= 32);
        if bits == 0 {
            return Some(0);
        }
        let byte_offset = self.pos / 8;
        let bit_in_byte = self.pos % 8;
        let total_bits = bits as usize + bit_in_byte;
        // Bound reads to covered bytes so complete terminal fields do not require packet padding.
        let span = total_bits.div_ceil(8);
        if byte_offset.checked_add(span)? > self.data.len() {
            return None;
        }
        let mut bytes = [0u8; 8];
        bytes[..span].copy_from_slice(&self.data[byte_offset..byte_offset + span]);
        let value = u64::from_le_bytes(bytes);
        let mask = if bits == 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        self.pos += bits as usize;
        Some((value >> bit_in_byte) & mask)
    }
}

// vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — header packs actorId(32),
// trg_sum(6), res_sum(4), cmd_no(4), cmd_arg(32), info(32), then per target actorId(32) +
// resultCount(4). Only the first target is read: walking the rest requires re-walking the
// variable-length result blocks, and XIM likewise attaches to `context.primaryTargetId`
// (ParticleGeneratorAttachment.kt updateAssociatedPosition sourceActor).
#[derive(Debug, Clone, Copy)]
pub struct Battle2Header {
    pub actor_id: u32,
    /// None preserves a truncated header distinction; zero is a complete received value.
    pub info: Option<u32>,
    pub action_id: u32,
    pub action_kind: u8,
    pub primary_target_id: Option<u32>,
    /// Complete first-result value; absence preserves missing or truncated input.
    pub first_value: Option<u32>,

    // 0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — the first result block's resolution(3), kind(2, skipped), and
    // animation(12). Decoded only for `CATEGORY_BASIC_ATTACK`: there `animation` is the swing
    // slot (attack.h AttackAnimation) and these are the only per-swing data — which arm swung and whether
    // it landed. For any other category `animation` is a skill/anim id whose low values would
    // decode as a fabricated swing, so this stays `None`. A target-less or truncated body
    // carries no result at all.
    pub first_result: Option<ffxi_proto::melee::MeleeResult>,

    // The same 12 `animation` bits, uninterpreted. For every non-attack category this is the
    // index the caster's effect DAT is keyed by — LSB fills it from the spell's/ability's/
    // weapon skill's own animation column (charentity.cpp CCharEntity::OnAbility, 1602; magic_state.cpp), which
    // is what the client resolves against its file table rather than the action id.
    pub animation: Option<u16>,

    /// The first result block's outcome bits, read for every category (unlike `first_result`,
    /// which is gated to basic attacks). Absent when no result block was read.
    pub first_outcome: Option<ffxi_proto::melee::ResultOutcome>,
}

// KULUU_COMBAT_LOG=1 - ground-truth trace of BATTLE2 packets: re-reads the header bits
// independently (same order as vendor/server/src/map/packets/s2c/0x028_battle2.cpp) so "the
// packet carries no result block" is distinguishable from
// "our parser dropped it". Read-only; no behaviour change.
fn combat_log_enabled() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag(&ONCE, "KULUU_COMBAT_LOG")
}

fn battle2_debug_dump(data: &[u8]) {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32).map(|v| v as u32);
    let trg_sum = br.read(6);
    let _res_sum = br.read(4);
    let kind = br.read(4);
    let action_id = br.read(32).map(|v| v as u32);
    let _info = br.read(32);
    let target = br.read(32).map(|v| v as u32);
    let nres = br.read(4);
    let first = matches!(nres, Some(n) if n > 0).then(|| {
        (
            br.read(3),  // resolution
            br.read(2),  // kind
            br.read(12), // animation
            br.read(5),  // info
            br.read(2),  // hitDistortion
            br.read(3),  // knockback
                         // vendor/server/src/map/packets/s2c/0x028_battle2.cpp
        )
    });
    tracing::debug!(
        target: "combat",
        "COMBAT_B2 len={} actor={:?} trg_sum={:?} kind={:?} actid={:?} target={:?} nres={:?} first=(res,kind,anim,info,dist,kb)={:?}",
        data.len(),
        actor_id,
        trg_sum,
        kind,
        action_id,
        target,
        nres,
        first
    );
}

pub fn decode_battle2_header(data: &[u8]) -> Option<Battle2Header> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let action_kind = br.read(4)? as u8;
    let action_id = br.read(32)? as u32;
    let info = br.read(32).map(|value| value as u32);
    // LSB rounds the packet to a 4-byte size (basic.h setSize), so a target carrying no results can
    // end the body before these trailing reads. Degrade to "no target" rather than dropping the
    // whole action — the sibling decode_battle2_action tolerates the same short payload.
    let primary_target_id = br.read(32).filter(|_| trg_sum > 0).map(|id| id as u32);
    // vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack -
    // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3) in LSB write
    // order.
    let first = primary_target_id
        .and_then(|_| br.read(4))
        .filter(|count| *count > 0)
        .and_then(|_| {
            let resolution = br.read(3)? as u8;
            let _kind = br.read(2)?;
            let animation = br.read(12)? as u16;
            let info = br.read(5)? as u8;
            let hit_distortion = br.read(2)? as u8;
            let knockback = br.read(3)? as u8;
            let outcome =
                ffxi_proto::melee::ResultOutcome::from_wire(info, hit_distortion, knockback);
            Some((resolution, animation, outcome))
        });
    let first_value = first.and_then(|_| br.read(17)).map(|value| value as u32);
    let first_result = first
        .filter(|_| action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK)
        .and_then(|(resolution, animation, outcome)| {
            ffxi_proto::melee::MeleeResult::from_wire(
                resolution,
                animation,
                outcome.info,
                outcome.hit_distortion,
                outcome.knockback,
            )
        });
    Some(Battle2Header {
        actor_id,
        info,
        action_id,
        action_kind,
        primary_target_id,
        first_result,
        first_value,
        animation: first.map(|(_, animation, _)| animation),
        first_outcome: first.map(|(_, _, outcome)| outcome),
    })
}

fn decode_battle2_action(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    mes_basic: Option<&MesBasicTables>,
    self_id: u32,
    party: &PartyRoster,
) -> Vec<ChatLine> {
    let mut out: Vec<ChatLine> = Vec::new();

    let mut br = BattleBitReader::new(data, 8);

    let actor_id = match br.read(32) {
        Some(v) => v as u32,
        None => return out,
    };
    let trg_sum = br.read(6).unwrap_or(0) as usize;
    let _res_sum = br.read(4);

    let cmd_no = br.read(4).unwrap_or(0) as u8;
    let cmd_arg = match br.read(32) {
        Some(v) => v as u32,
        None => return out,
    };
    let _info = br.read(32);

    let cas_name = name_for_id(actor_id, name_cache);
    let cas_articleless = battle_name_is_articleless(actor_id, &cas_name, kind_cache);

    for _t in 0..trg_sum.min(15) {
        let Some(target_id) = br.read(32) else {
            return out;
        };
        let result_sum = br.read(4).unwrap_or(0) as usize;
        let tar_name = name_for_id(target_id as u32, name_cache);
        let tar_articleless = battle_name_is_articleless(target_id as u32, &tar_name, kind_cache);

        for _r in 0..result_sum.min(8) {
            let _miss = br.read(3);
            let _kind = br.read(2);
            let _sub_kind = br.read(12);
            let _info = br.read(5);
            let _scale = br.read(5);
            let value = br.read(17).unwrap_or(0) as u32;
            let message_num = br.read(10).unwrap_or(0) as u16;
            let _modifier = br.read(31);

            let has_proc = br.read(1).unwrap_or(0) != 0;
            let mut proc_message: u16 = 0;
            let mut proc_value: u32 = 0;
            if has_proc {
                let _proc_kind = br.read(6);
                let _proc_info = br.read(4);
                proc_value = br.read(17).unwrap_or(0) as u32;
                proc_message = br.read(10).unwrap_or(0) as u16;
            }

            let has_react = br.read(1).unwrap_or(0) != 0;
            let mut react_message: u16 = 0;
            let mut react_value: u32 = 0;
            if has_react {
                let _react_kind = br.read(6);
                let _react_info = br.read(4);
                react_value = br.read(14).unwrap_or(0) as u32;
                react_message = br.read(10).unwrap_or(0) as u16;
            }

            // One parameter array per result, so an entry reads whichever
            // block's value it names — the additional-effect and spikes lines
            // address slots of their own.
            // ffxi-dat/src/sysmes.rs
            let mut numbers = [0i64; sysmes::PARAM_SLOTS];
            numbers[MES_PARAM_ACTION_ID] = cmd_arg as i64;
            numbers[MES_PARAM_MAIN_VALUE] = value as i64;
            numbers[MES_PARAM_ADDITIONAL_EFFECT_VALUE] = proc_value as i64;
            numbers[MES_PARAM_SPIKES_VALUE] = react_value as i64;

            for (num, amount) in [
                (message_num, value),
                (proc_message, proc_value),
                (react_message, react_value),
            ] {
                if num == 0 {
                    continue;
                }
                let mut lines = build_battle2_line(
                    mes_basic,
                    num,
                    &cas_name,
                    &tar_name,
                    cas_articleless,
                    tar_articleless,
                    amount,
                    cmd_arg,
                    cmd_no,
                    numbers,
                );
                tracing::debug!(
                    target: "kuluu_session::battle_message",
                    message_num = num,
                    cas_id = actor_id,
                    tar_id = target_id,
                    category = cmd_no,
                    lines = lines.len(),
                );
                battle_log_mode::classify(
                    &mut lines,
                    num,
                    actor_id,
                    target_id as u32,
                    self_id,
                    party,
                    entity_kind(actor_id, kind_cache),
                );
                out.extend(lines);
            }
        }
    }

    out
}

fn is_start_category(cmd_no: u8) -> bool {
    matches!(cmd_no, 7 | 8 | 9 | 10 | 12)
}

/// Walks every target and result of a 0x028 (the same bit layout
/// `decode_battle2_action` reads, vendor/server/src/map/packets/s2c/0x028_battle2.cpp
/// GP_SERV_COMMAND_BATTLE2::pack) and collects the targets whose result landed
/// with a knockback level. A miss carries no shove (research/xim
/// EffectRoutineInstance.kt handleKnockBackRoutine, `context.missed()`), and
/// LSB zeroes the level on an evade anyway (entities/battle_entity.cpp).
/// `None` when nothing knocked back, so the caller sends nothing.
fn decode_battle2_knockbacks(data: &[u8]) -> Option<(u32, Vec<crate::state::KnockbackHit>)> {
    use ffxi_proto::melee::ActionResolution;
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)? as usize;
    let _res_sum = br.read(4)?;
    let _cmd_no = br.read(4)?;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;

    let mut hits = Vec::new();
    for _t in 0..trg_sum.min(15) {
        let target_id = br.read(32)? as u32;
        let result_sum = br.read(4)? as usize;
        for _r in 0..result_sum.min(8) {
            let resolution = br.read(3)? as u8;
            let _kind = br.read(2)?;
            let _animation = br.read(12)?;
            let _info = br.read(5)?;
            let _hit_distortion = br.read(2)?;
            let level = br.read(3)? as u8;
            let _param = br.read(17)?;
            let _message = br.read(10)?;
            let _modifier = br.read(31)?;
            if br.read(1)? != 0 {
                let _proc_kind = br.read(6)?;
                let _proc_info = br.read(4)?;
                let _proc_param = br.read(17)?;
                let _proc_message = br.read(10)?;
            }
            if br.read(1)? != 0 {
                let _react_kind = br.read(6)?;
                let _react_info = br.read(4)?;
                let _react_value = br.read(14)?;
                let _react_message = br.read(10)?;
            }
            let landed = !matches!(
                ActionResolution::from_wire(resolution),
                Some(ActionResolution::Miss) | None
            );
            if landed && level > 0 {
                hits.push(crate::state::KnockbackHit { target_id, level });
            }
        }
    }
    (!hits.is_empty()).then_some((actor_id, hits))
}

/// The add-effect kind of the first target's first result of a 0x028 (the same bit layout
/// `decode_battle2_action` reads), the only result the client's additional-effect stage reads.
/// `None` when that result carries no add-effect block or its kind is zero, so the caller sends
/// nothing.
fn decode_battle2_additional_effect(data: &[u8]) -> Option<crate::state::AdditionalEffect> {
    let mut br = BattleBitReader::new(data, 8);
    let actor_id = br.read(32)? as u32;
    let trg_sum = br.read(6)?;
    let _res_sum = br.read(4)?;
    let _cmd_no = br.read(4)?;
    let _cmd_arg = br.read(32)?;
    let _info = br.read(32)?;
    if trg_sum == 0 {
        return None;
    }
    let target_id = br.read(32)? as u32;
    if br.read(4)? == 0 {
        return None;
    }
    // resolution(3), kind(2), animation(12), info(5), hitDistortion(2), knockback(3),
    // value(17), message(10), modifier(31).
    for bits in [3, 2, 12, 5, 2, 3, 17, 10, 31] {
        br.read(bits)?;
    }
    if br.read(1)? == 0 {
        return None;
    }
    let kind = br.read(6)? as u8;
    (kind != 0).then_some(crate::state::AdditionalEffect {
        actor_id,
        target_id,
        kind,
    })
}

fn build_battle2_line(
    mes_basic: Option<&MesBasicTables>,
    message_num: u16,
    cas_name: &str,
    tar_name: &str,
    cas_articleless: bool,
    tar_articleless: bool,
    amount: u32,
    action_id: u32,
    category: u8,
    numbers: [i64; sysmes::PARAM_SLOTS],
) -> Vec<ChatLine> {
    let sender = if subject_is_tar(message_num) {
        tar_name
    } else {
        cas_name
    };
    if let Some(lines) = compose_mes_basic(
        mes_basic,
        message_num,
        cas_name,
        tar_name,
        cas_articleless,
        tar_articleless,
        numbers,
        sender,
    ) {
        return lines;
    }

    let Some(raw) = fallback_template(message_num) else {
        return Vec::new();
    };
    let resource_id = if is_start_category(category) {
        amount
    } else {
        action_id
    };
    let text = substitute_battle_placeholders(
        &raw,
        cas_name,
        tar_name,
        cas_articleless,
        tar_articleless,
        amount,
        0,
        message_num,
        Some(resource_id),
    );
    vec![ChatLine {
        spans: Vec::new(),
        channel: battle_line_channel(message_num),
        sender: sender.to_string(),
        text,
        server_ts: 0,
        relation: None,
    }]
}

/// Message-parameter slots a battle packet fills. The entry addresses them by
/// index, so which one carries the action id and which the result's value is
/// what makes `<entity> readies <skill>` (id in the value slot, action id zero)
/// and `<entity> uses <skill>. ...` (id in the action slot) read from the same
/// grammar.
const MES_PARAM_ACTION_ID: usize = 0;
const MES_PARAM_MAIN_VALUE: usize = 1;
const MES_PARAM_ADDITIONAL_EFFECT_VALUE: usize = 2;
const MES_PARAM_SPIKES_VALUE: usize = 3;

/// The battle message whose basic-message text is only the placeholder "Special
/// lookup for various trust party messages."; the line comes from the trust
/// speech table (`ffxi_dat::trust_message`), and `data1` is the entry index.
const MSG_TRUST_PARTY: u16 = 711;

/// Chat-log mode of a trust's line: cyan in the reference
/// (artifacts/parity-survey-61fc/w2/pairs/tr-01.png, "(Shantotto) It's far too late ...").
const TRUST_SPEECH_LOG_MODE: u8 = 210;

/// The line a trust speaks, printed with the party-style "(Name) " prefix. An
/// unresolved speaker or slot logs once per message and prints nothing, so the
/// placeholder text never reaches the chat log.
fn trust_party_lines(
    mes_basic: Option<&MesBasicTables>,
    speaker: &str,
    index: u32,
) -> Vec<ChatLine> {
    let line = mes_basic
        .and_then(|t| t.trust_speech.as_ref())
        .and_then(|table| table.line(index));
    let Some(line) = line else {
        tracing::info!(speaker, index, "trust party message has no speech line");
        return Vec::new();
    };
    vec![ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(TRUST_SPEECH_LOG_MODE),
        },
        sender: speaker.to_string(),
        text: format!("({speaker}) {line}"),
        server_ts: 0,
        relation: None,
    }]
}

/// The install's own wording for a battle message, or `None` when there is no
/// readable table or the entry needs a control code the composer cannot render.
fn compose_mes_basic(
    mes_basic: Option<&MesBasicTables>,
    message_num: u16,
    cas_name: &str,
    tar_name: &str,
    cas_articleless: bool,
    tar_articleless: bool,
    numbers: [i64; sysmes::PARAM_SLOTS],
    sender: &str,
) -> Option<Vec<ChatLine>> {
    let tables = mes_basic?;
    let table = &tables.dat;
    let index = message_num as usize;
    let refs = table.resource_refs(index);
    let resolved: Vec<String> = refs
        .iter()
        .map(|r| mes_basic_resource_name(tables, r.kind, numbers[r.slot] as u32))
        .collect();
    let item_slots = table.item_refs(index);
    let item_names: Vec<String> = item_slots
        .iter()
        .map(|&slot| tables.item_log_name(numbers.get(slot).copied().unwrap_or(0) as u16))
        .collect();
    let mut params = sysmes::SysMesParams {
        numbers,
        caster_name: Some(cas_name),
        caster_article: !cas_articleless,
        target_name: Some(tar_name),
        target_article: !tar_articleless,
        ..Default::default()
    };
    for (r, name) in refs.iter().zip(&resolved) {
        params.names[r.slot] = Some(name);
    }
    for (&slot, name) in item_slots.iter().zip(&item_names) {
        if let Some(param) = params.items.get_mut(slot) {
            *param = Some(name);
        }
    }
    let line = table.message(index, &params)?;
    Some(
        line.lines
            .iter()
            .map(|spans| ChatLine {
                spans: spans
                    .iter()
                    .map(|s| ChatSpan {
                        text: s.text.clone(),
                        kind: match s.kind {
                            sysmes::SpanKind::Text => ChatSpanKind::Text,
                            sysmes::SpanKind::Item => ChatSpanKind::Item,
                            sysmes::SpanKind::KeyItem => ChatSpanKind::KeyItem,
                        },
                    })
                    .collect(),
                channel: ChatChannel::Battle,
                sender: sender.to_string(),
                text: spans.iter().map(|s| s.text.as_str()).collect(),
                server_ts: 0,
                relation: None,
            })
            .collect(),
    )
}

fn mes_basic_resource_name(
    tables: &MesBasicTables,
    kind: sysmes::MesBasicResource,
    id: u32,
) -> String {
    match kind {
        sysmes::MesBasicResource::CombatSkill => tables
            .check_phrase(id)
            .or_else(|| ffxi_vocab::skill_names::lookup(id as u8).map(str::to_string))
            .unwrap_or_else(|| format!("skill #{id}")),
        sysmes::MesBasicResource::Spell => tables.spell_log_name(id as u16),
        // Monster TP moves read the install table ("Sandblast", "Ka-thwack");
        // weapon skills and unread installs keep the built-in names.
        sysmes::MesBasicResource::WeaponSkill => tables
            .mob_skill_name(id)
            .or_else(|| ffxi_vocab::tp_move_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("skill #{id}")),
        sysmes::MesBasicResource::JobAbility => ability_name(id),
        // The install's noun keeps the table's own case ("stun", "Protect").
        // The built-in names are capitalized menu forms and stay a fallback.
        sysmes::MesBasicResource::StatusEffect => tables
            .status_noun(id as u16)
            .or_else(|| ffxi_vocab::status_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("status #{id}")),
        // The install's adjective form ("paralyzed"). Without the install table
        // the noun is the closest wording left.
        sysmes::MesBasicResource::StatusAdjective => tables
            .status_adjective(id as u16)
            .or_else(|| ffxi_vocab::status_names::lookup(id as u16).map(str::to_string))
            .unwrap_or_else(|| format!("status #{id}")),
    }
}

/// Lazily opens the basic-message table, once, and remembers a miss so an
/// install without one costs a single attempt rather than one per battle line.
/// The install's battle-message table plus the item table its inline item
/// tags name from. Item names come from the item DAT because retail prints the
/// chat-log form ("hatchling shield"), not the scraped display name.
pub(crate) struct MesBasicTables {
    dat: MesBasicDat,
    items: Option<ffxi_dat::item_dat::ItemTable>,
    trust_speech: Option<ffxi_dat::trust_message::TrustMessageTable>,
    /// The install's spell names by spell id, which keep the punctuation the
    /// built-in table drops ("Utsusemi: Ichi"). `None` when the install's
    /// spell catalog could not be read.
    spell_names: Option<std::collections::HashMap<u16, String>>,
    /// The install's status-effect name table, which holds the noun and
    /// adjective forms that battle lines print.
    status_names: Option<sysmes::StatusNameDat>,
    /// The install's combat-skill name table, whose upper entries are the
    /// `/check` difficulty phrases.
    skill_names: Option<sysmes::SkillNameDat>,
    /// The install's monster TP move names, for action ids from 256.
    mob_skill_names: Option<sysmes::MobSkillNameDat>,
}

/// The install's spell names by spell id, read from the spell catalog.
fn install_spell_names(root: &ffxi_dat::DatRoot) -> Option<std::collections::HashMap<u16, String>> {
    use ffxi_dat::spell_catalog::{OriginalSpellCatalog, SpellId, SPELL_TEXT_SLOT_COUNT};
    let catalog = OriginalSpellCatalog::open(root)
        .map_err(|e| tracing::warn!(error = %e, "no install spell names; battle lines use the built-in names"))
        .ok()?;
    Some(
        (1..SPELL_TEXT_SLOT_COUNT as u16)
            .filter_map(|id| {
                let entry = catalog.entry(SpellId(id)).ok()?;
                (!entry.name.is_empty()).then(|| (id, entry.name.to_owned()))
            })
            .collect(),
    )
}

fn spell_display_name(
    install: Option<&std::collections::HashMap<u16, String>>,
    spell_id: u16,
) -> String {
    install
        .and_then(|names| names.get(&spell_id).cloned())
        .or_else(|| ffxi_vocab::spell_names::lookup(spell_id).map(str::to_string))
        .unwrap_or_else(|| format!("spell #{spell_id}"))
}

impl MesBasicTables {
    pub(crate) fn open(root: &ffxi_dat::DatRoot) -> Option<Self> {
        Some(Self {
            dat: MesBasicDat::open(root)?,
            items: Some(ffxi_dat::item_dat::ItemTable::open_from_root(root)),
            trust_speech: ffxi_dat::trust_message::TrustMessageTable::open(root),
            spell_names: install_spell_names(root),
            status_names: sysmes::StatusNameDat::open(root),
            skill_names: sysmes::SkillNameDat::open(root),
            mob_skill_names: sysmes::MobSkillNameDat::open(root),
        })
    }

    #[cfg(test)]
    pub(crate) fn from_dat(dat: MesBasicDat) -> Self {
        Self {
            dat,
            items: None,
            trust_speech: None,
            spell_names: None,
            status_names: None,
            skill_names: None,
            mob_skill_names: None,
        }
    }

    /// A monster TP move's name from the install table.
    fn mob_skill_name(&self, id: u32) -> Option<String> {
        self.mob_skill_names.as_ref()?.name(id)
    }

    /// The `/check` difficulty phrase the combat-skill tag names for ids
    /// 64..=71, from the install table.
    fn check_phrase(&self, id: u32) -> Option<String> {
        self.skill_names.as_ref()?.check_phrase(id as usize)
    }

    /// A status effect's noun form ("stun") from the install table.
    fn status_noun(&self, status_id: u16) -> Option<String> {
        self.status_names.as_ref()?.noun(status_id)
    }

    /// A status effect's adjective form ("paralyzed") from the install table.
    fn status_adjective(&self, status_id: u16) -> Option<String> {
        self.status_names.as_ref()?.adjective(status_id)
    }

    /// A spell's name as the install prints it, else the built-in name.
    fn spell_log_name(&self, spell_id: u16) -> String {
        spell_display_name(self.spell_names.as_ref(), spell_id)
    }

    fn item_log_name(&self, item_id: u16) -> String {
        self.items
            .as_ref()
            .and_then(|t| t.lookup(item_id))
            .map(|i| i.log_name)
            .filter(|n| !n.is_empty())
            .or_else(|| ffxi_vocab::item_names::lookup(item_id).map(str::to_string))
            .unwrap_or_else(|| format!("item #{item_id}"))
    }
}

struct MesBasicResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<MesBasicTables>>,
}

impl MesBasicResolver {
    fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self { root, table: None }
    }

    fn table(&mut self) -> Option<&MesBasicTables> {
        let root = self.root.as_ref();
        self.table
            .get_or_insert_with(|| {
                let loaded = root.and_then(|r| MesBasicTables::open(r));
                if loaded.is_none() {
                    tracing::info!(
                        "basic-message DAT (ROM/27/72) unavailable - battle lines fall back to the scraped msg_basic wording"
                    );
                }
                loaded
            })
            .as_ref()
    }
}

fn fallback_template(message_num: u16) -> Option<std::borrow::Cow<'static, str>> {
    for &(id, template) in FALLBACK_TEMPLATES {
        if id == message_num {
            return Some(std::borrow::Cow::Borrowed(template));
        }
    }
    ffxi_vocab::msg_basic::lookup(message_num).map(std::borrow::Cow::Borrowed)
}

/// Inviter name from s2c 0x0DC GROUP_SOLICIT_REQ (sName[16] at body offset 8).
fn decode_party_invitation(data: &[u8]) -> Option<String> {
    const NAME_OFFSET: usize = 8;
    const NAME_LEN: usize = 16;
    let raw = data.get(NAME_OFFSET..NAME_OFFSET + NAME_LEN)?;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(NAME_LEN);
    let name = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// The message number of an s2c 0x009 body.
fn std_message_number(data: &[u8]) -> Option<u16> {
    const MES_NO_OFFSET: usize = 6;
    Some(u16::from_le_bytes(
        data.get(MES_NO_OFFSET..MES_NO_OFFSET + 2)?
            .try_into()
            .ok()?,
    ))
}

/// The text parameters of an s2c 0x009 body. The server writes them as
/// `<key> <value>` pairs after the attribute byte: the sale reply carried
/// "Para0 4148 Para1 2" (docs/shop-transaction-observations.json) and the
/// `/random` reply "string2 Surveyref string3 364"
/// (artifacts/parity-survey-f643-commands/scope-check). A missing parameter
/// is zero or absent.
#[derive(Debug, Default, PartialEq)]
struct StdMessageParams {
    numbers: [u32; 2],
    strings: [Option<String>; ffxi_dat::sysmes::PARAM_SLOTS],
}

fn std_message_text_params(data: &[u8]) -> StdMessageParams {
    const TEXT_OFFSET: usize = 9;
    let raw = data.get(TEXT_OFFSET..).unwrap_or_default();
    let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
    let text = std::str::from_utf8(&raw[..end]).unwrap_or_default();
    let mut params = StdMessageParams::default();
    let mut words = text.split_ascii_whitespace();
    while let (Some(key), Some(value)) = (words.next(), words.next()) {
        let slot = |prefix: &str| key.strip_prefix(prefix)?.parse::<usize>().ok();
        if let Some(slot) = slot("Para") {
            if let (Some(param), Ok(value)) = (params.numbers.get_mut(slot), value.parse()) {
                *param = value;
            }
        } else if let Some(slot) = slot("string") {
            if let Some(param) = params.strings.get_mut(slot) {
                *param = Some(value.to_owned());
            }
        }
    }
    params
}

/// The first two numeric parameters of an s2c 0x009 body.
#[cfg(test)]
fn std_message_params(data: &[u8]) -> [u32; 2] {
    std_message_text_params(data).numbers
}

/// The shop row index and count of an s2c 0x03F purchase reply.
fn decode_shop_buy(data: &[u8]) -> Option<(u16, u32)> {
    Some((
        u16::from_le_bytes(data.get(0..2)?.try_into().ok()?),
        u32::from_le_bytes(data.get(4..8)?.try_into().ok()?),
    ))
}

/// Party-related MsgStd texts carried by s2c 0x009
/// (vendor/server/src/map/enums/msg_std.h).
fn std_message_party_text(data: &[u8]) -> Option<&'static str> {
    let mes_no = std_message_number(data)?;
    Some(match mes_no {
        11 => "Your invitation was declined.",
        12 => "That person is a party member.",
        21 => "You are not the party leader.",
        23 => "You cannot invite that person at this time.",
        36 => "There are no party members.",
        _ => return None,
    })
}

/// Character id for a `/pcmd add` name: a case-insensitive match among
/// known entity and party names, never the player.
fn party_invite_target(
    name: &str,
    name_cache: &std::collections::HashMap<u32, String>,
    self_char_id: Option<u32>,
) -> Option<u32> {
    let wanted = name.trim();
    let mut matches: Vec<u32> = name_cache
        .iter()
        .filter(|(id, known)| Some(**id) != self_char_id && known.eq_ignore_ascii_case(wanted))
        .map(|(id, _)| *id)
        .collect();
    // Player character ids are small; NPC ids carry the zone in high bits.
    matches.sort_unstable();
    matches.first().copied()
}

// vendor/server/src/map/enums/msg_std.h MsgStd Examine — "<name> examines you.", sent to
// the checked PC via 0x009 (vendor/server/src/map/packets/c2s/0x0dd_equip_inspect.cpp GP_CLI_COMMAND_EQUIP_INSPECT::process).
const MSG_STD_EXAMINE: u16 = 89;
const EXAMINE_LOG_MODE: u8 = 208;

/// The chat-log message type of the Moogle's line on entering the Layout
/// view, as the reference logged it.
const LAYOUT_LINE_LOG_MODE: u8 = 141;

// s2c 0x009 GP_SERV_COMMAND_MESSAGE body: UniqueNo u32 @0, ActIndex u16 @4,
// MesNo u16 @6, Attr u8 @8 (vendor/server/src/map/packets/s2c/0x009_message.h GP_SERV_COMMAND_MESSAGE UniqueNo).
fn decode_std_message_examine(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
) -> Option<ChatLine> {
    const UNIQUE_NO_OFFSET: usize = 0;
    const MES_NO_OFFSET: usize = 6;
    let unique_no = u32::from_le_bytes(
        data.get(UNIQUE_NO_OFFSET..UNIQUE_NO_OFFSET + 4)?
            .try_into()
            .ok()?,
    );
    let mes_no = u16::from_le_bytes(
        data.get(MES_NO_OFFSET..MES_NO_OFFSET + 2)?
            .try_into()
            .ok()?,
    );
    if mes_no != MSG_STD_EXAMINE {
        return None;
    }
    let name = name_for_id(unique_no, name_cache);
    Some(ChatLine {
        spans: Vec::new(),
        // The installed system entry of this number selects log mode 208,
        // the colour the reference drew the line in.
        channel: ChatChannel::GameMessage {
            log_mode: Some(EXAMINE_LOG_MODE),
        },
        sender: name.clone(),
        text: format!("{name} examines you."),
        server_ts: 0,
        relation: None,
    })
}

/// Log message type of the seller's browse line, as the reference logged it.
const BAZAAR_BROWSE_LOG_MODE: u8 = 121;

/// The seller's line for an s2c 0x108 bazaar-shopping packet: UniqueNo u32 @0,
/// State u32 @4 (0 = entered), HideLevel u8 @8, ActIndex u16 @10, sName[16] @12.
/// Leaving prints nothing in the reference.
fn decode_bazaar_shopping_line(data: &[u8]) -> Option<ChatLine> {
    const NAME_OFFSET: usize = 12;
    const NAME_LEN: usize = 16;
    const STATE_ENTER: u32 = 0;
    let state = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
    if state != STATE_ENTER {
        return None;
    }
    let raw = data.get(NAME_OFFSET..NAME_OFFSET + NAME_LEN)?;
    let end = raw.iter().position(|b| *b == 0).unwrap_or(NAME_LEN);
    let name = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    Some(ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::GameMessage {
            log_mode: Some(BAZAAR_BROWSE_LOG_MODE),
        },
        sender: name.clone(),
        text: format!("{name} begins to browse the merchandise in your bazaar."),
        server_ts: 0,
        relation: None,
    })
}

/// The `/check` and `/checkparam` result messages. The first line of a check
/// names the difficulty phrase through the combat-skill tag, so slot 1 is the
/// phrase's table entry, not a number to print.
fn is_check_message(message_num: u16) -> bool {
    matches!(message_num, 170..=178 | 712..=715 | 731 | 733)
}

fn synth_check_line(
    message_num: u16,
    data1: u32,
    data2: u32,
    cas_name: &str,
    tar_name: &str,
) -> Option<String> {
    match message_num {
        170..=178 => Some(render_check_mob(message_num, data1, data2, tar_name)),

        712 => Some(format!("Main weapon — Accuracy: {data1}, Attack: {data2}.")),
        713 => {
            if data1 == 0 && data2 == 0 {
                Some("Auxiliary weapon: none equipped.".to_string())
            } else {
                Some(format!(
                    "Auxiliary weapon — Accuracy: {data1}, Attack: {data2}."
                ))
            }
        }
        714 => {
            if data1 == 0 && data2 == 0 {
                Some("Ranged weapon: none equipped.".to_string())
            } else {
                Some(format!(
                    "Ranged weapon — Accuracy: {data1}, Attack: {data2}."
                ))
            }
        }
        715 => Some(format!("Evasion: {data1}, Defense: {data2}.")),
        731 => Some(format!("Checking {tar_name}'s item level…")),
        733 => Some(format!("Checking {cas_name}'s parameters on {tar_name}.")),

        _ => None,
    }
}

fn render_check_mob(message_num: u16, data1: u32, data2: u32, tar_name: &str) -> String {
    let total: i32 = message_num as i32 - 174;

    let eva_off = if total <= -2 {
        -3
    } else if total >= 2 {
        3
    } else {
        0
    };
    let def_off = total - eva_off;

    let difficulty = match data2.saturating_sub(64) {
        0 => "Too Weak",
        1 => "Incredibly Easy Prey",
        2 => "Easy Prey",
        3 => "Decent Challenge",
        4 => "Even Match",
        5 => "Tough",
        6 => "Very Tough",
        7 => "Incredibly Tough",

        _ => "Unknown",
    };

    let mut line = format!("{tar_name} (Lv. {data1}) — {difficulty}.");
    let def_str = match def_off {
        -1 => Some("high defense"),
        1 => Some("low defense"),
        _ => None,
    };
    let eva_str = match eva_off {
        -3 => Some("high evasion"),
        3 => Some("low evasion"),
        _ => None,
    };
    match (def_str, eva_str) {
        (Some(d), Some(e)) => line.push_str(&format!(" It has {d} and {e}.")),
        (Some(d), None) => line.push_str(&format!(" It has {d}.")),
        (None, Some(e)) => line.push_str(&format!(" It has {e}.")),
        (None, None) => {}
    }
    line
}

// Wording of last resort, for a session with no readable install: the client's
// own basic-message table (ffxi_dat::sysmes::MesBasicDat, ROM/27/72.DAT) is
// what composes these lines when one is reachable, and it is the only source
// that is right for both eras - the horizonxi-2023 and retail-2026-09 tables
// hold 1024 index-stable entries that differ in wording at eleven of them.
//
// The scraped fallback under this one, ffxi_vocab::msg_basic, reads the
// trailing comment on each msg_basic.h enumerator, which fails the client two
// ways. Id 116 (the generic "uses <ability>" line shared by no-numeric buff JAs
// like Boost id39 / Warcry id32; abilities.sql message1=116) has no enumerator
// at all, so lookup(116) is None and the self-JA battle line goes missing. And
// wherever LSB's comment writes a bare ".." instead of a named token, the
// scrape has no way to know which value belongs there - 100/101 are what an
// ability with message1=0 falls back to (charentity.cpp
// CCharEntity::OnAbility), so every plain job ability logged "<player> uses ..".
// vendor/server/src/map/enums/msg_basic.h MsgBasic CounterAbsByShadow.
// The 420-427 Corsair roll family is deliberately absent: those need two
// numbers and a status effect that data1/data2 alone cannot supply.
const FALLBACK_TEMPLATES: &[(u16, &str)] = &[
    (
        14,
        "The <player>'s attack is countered by the <target>. <number> of <player>'s shadows absorbs the damage and disappears.",
    ),
    (
        31,
        "<number> of <target>'s shadows absorb the damage and disappears.",
    ),
    (100, "The <player> uses <ability>."),
    (101, "The <player> uses <ability>."),
    (
        102,
        "The <player> uses <ability>. <target> recovers <number> HP.",
    ),
    (
        103,
        "The <player> uses <ability>. <target> recovers <number> HP.",
    ),
    (116, "<player> uses <ability>."),
    (
        136,
        "The <player> uses <ability>. <target> is now under the <player>'s control.",
    ),
    (
        137,
        "The <player> uses <ability>. The <player> fails to charm <target>.",
    ),
    (
        317,
        "The <player> uses <ability>. <target> takes <number> points of damage.",
    ),
    (324, "The <player> uses <ability>, but misses <target>."),
    // 565 (MsgBasic::Obtains) is only ever sent with gil as the argument —
    // vendor/server/src/map/utils/charutils.cpp DistributeGil (party split) and :4763
    // (solo) both push gil into GP_SERV_COMMAND_BATTLE_MESSAGE, and
    // vendor/server/scripts/globals/regimes.lua xi.regime.checkRegime names it FOV_OBTAINS_GIL —
    // so the scraped "<target> obtains <amount>." is rendered with the gil
    // unit (retail wording tracked in kuluu-us91).
    (565, "<target> obtains <amount> gil."),
];

// Ids above that intentionally shadow a scraped msg_basic entry: for all but
// 565 the LSB enumerator comment elides tokens as a bare "..", so the scrape
// carries an unusable template (see the WHY atop FALLBACK_TEMPLATES); 565's
// reason is on its entry. Guarded by
// tests::fallback_templates_only_shadow_msg_basic_deliberately.
/// Maps a decoded 0x044 PUP record to its snapshot form.
fn automaton_snapshot(
    record: ffxi_proto::automaton::AutomatonRecord,
) -> kuluu_snapshot::SelfAutomaton {
    kuluu_snapshot::SelfAutomaton {
        sub: record.sub,
        opaque_prefix: record.opaque_prefix,
        set: record.set,
        unlocked_heads: record.unlocked_heads,
        unlocked_frames: record.unlocked_frames,
        unlocked_attachments: record.unlocked_attachments,
        name: record.name,
        hp: record.hp,
        mp: record.mp,
        skills: record.skills,
        attributes: record.attributes,
    }
}

#[cfg(test)]
const DELIBERATE_SHADOWS: &[u16] = &[14, 31, 100, 101, 102, 103, 136, 137, 317, 324, 565];

fn subject_is_tar(message_num: u16) -> bool {
    matches!(message_num, 97)
}

// The `<skill>` token is overloaded across msg_basic. These three are the skill-up lines,
// where the id is a *combat* skill (Dagger, Evasion) carried in the message's own data1.
// vendor/server/src/map/enums/msg_basic.h MsgBasic SkillGain.
const COMBAT_SKILL_MESSAGES: &[u16] = &[38, 53, 310];

// The one `<skill>` line whose id is an ability, not a weapon skill: only ability_state and
// petskill_state emit it, both with `param = ability id`
// (vendor/server/src/map/ai/states/ability_state.cpp CAbilityState::CAbilityState).
const READIES_ABILITY_MESSAGE: u16 = 326;

fn skill_name(message_num: u16, data1: u32, action_id: u32) -> String {
    if COMBAT_SKILL_MESSAGES.contains(&message_num) {
        return ffxi_vocab::skill_names::lookup(data1 as u8)
            .map(str::to_string)
            .unwrap_or_else(|| format!("skill #{data1}"));
    }
    if message_num == READIES_ABILITY_MESSAGE {
        return ability_name(action_id);
    }
    ffxi_vocab::tp_move_names::lookup(action_id as u16)
        .map(str::to_string)
        .unwrap_or_else(|| format!("skill #{action_id}"))
}

fn ability_name(action_id: u32) -> String {
    ffxi_vocab::ability_names::lookup(action_id as u16)
        .map(str::to_string)
        .unwrap_or_else(|| format!("ability #{action_id}"))
}

fn name_for_id(id: u32, name_cache: &std::collections::HashMap<u32, String>) -> String {
    if id == 0 {
        return "<no one>".to_string();
    }
    name_cache
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("#{:08X}", id))
}

#[derive(Clone, Copy)]
struct CachedEntityKind {
    kind: crate::state::EntityKind,
    trust: bool,
    /// Entity index of the last update that named this entity.
    act_index: u16,
    /// Union of the update flags received since the entity appeared.
    spawn_bits: u8,
}

impl From<crate::state::EntityKind> for CachedEntityKind {
    fn from(kind: crate::state::EntityKind) -> Self {
        Self {
            kind,
            trust: false,
            act_index: 0,
            spawn_bits: 0,
        }
    }
}

fn entity_kind(
    id: u32,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> Option<crate::state::EntityKind> {
    kind_cache.get(&id).map(|cached| cached.kind)
}

fn is_pc(id: u32, kind_cache: &std::collections::HashMap<u32, CachedEntityKind>) -> bool {
    kind_cache
        .get(&id)
        .is_some_and(|cached| cached.kind == crate::state::EntityKind::Pc)
}

/// Summoned pets whose names retail prints without an article. A jug pet keeps
/// its "the" (reference: "The HareFamiliar readies ..."), and the spawn data
/// carries nothing that tells the two apart, so the names decide.
const ARTICLELESS_PET_NAMES: &[&str] = &[
    "Wyvern",
    "Carbuncle",
    "Ifrit",
    "Shiva",
    "Garuda",
    "Titan",
    "Ramuh",
    "Leviathan",
    "Fenrir",
    "Diabolos",
    "Siren",
    "Cait Sith",
    "Alexander",
    "Odin",
];

fn battle_name_is_articleless(
    id: u32,
    name: &str,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> bool {
    kind_cache.get(&id).is_some_and(|cached| {
        cached.kind == crate::state::EntityKind::Pc
            || cached.trust
            || (cached.kind == crate::state::EntityKind::Pet
                && ARTICLELESS_PET_NAMES.contains(&name))
    })
}

/// Compose the chat line for a 0x05A MOTIONMES from the client-side emote
/// DialogTable, third-person for everyone (self wording is a retail unknown,
/// bead kuluu-d4u). Falls back to a name-only line when the DAT is absent or
/// lacks the entry.
fn emote_chat_line(
    m: &decode::MotionMes,
    self_char_id: u32,
    self_char_name: &str,
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    emote_text: &mut EmoteTextResolver,
) -> ChatLine {
    let name_of = |id: u32| -> String {
        if id == self_char_id {
            self_char_name.to_string()
        } else {
            name_for_id(id, name_cache)
        }
    };
    let cas_name = name_of(m.cas_unique_no);
    let targeted = m.targeted();
    let tar_name = targeted.then(|| name_of(m.tar_unique_no));
    // The "[the /]" article: NPCs/mobs keep "the ", player characters drop it.
    let target_article = targeted && !is_pc(m.tar_unique_no, kind_cache);
    let text = emote_text
        .table()
        .and_then(|t| {
            t.line(
                m.mes_num,
                targeted,
                &ffxi_dat::dmsg::EmoteLineContext {
                    caster: &cas_name,
                    target: tar_name.as_deref(),
                    target_article,
                },
            )
        })
        .unwrap_or_else(|| fallback_emote_text(&cas_name, m.mes_num));
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::Emote,
        sender: String::new(),
        text,
        server_ts: 0,
        relation: None,
    }
}

fn fallback_emote_text(cas_name: &str, mes_num: u16) -> String {
    use ffxi_proto::map::emote::{JOB_MESNUM_BASE, JOB_MESNUM_MAX};
    let command = if (JOB_MESNUM_BASE..=JOB_MESNUM_MAX).contains(&mes_num) {
        "jobemote".to_string()
    } else {
        u8::try_from(mes_num)
            .ok()
            .and_then(ffxi_vocab::emote_names::lookup)
            .map(str::to_lowercase)
            .unwrap_or_else(|| format!("emote{mes_num}"))
    };
    format!("{cas_name} uses /{command}.")
}

fn replace_named_token(s: &str, tok: &str, name: &str, articleless: bool) -> String {
    if articleless {
        s.replace(&format!("The {tok}"), name)
            .replace(&format!("the {tok}"), name)
            .replace(tok, name)
    } else {
        s.replace(tok, name)
    }
}

fn substitute_battle_placeholders(
    raw: &str,
    cas_name: &str,
    tar_name: &str,
    cas_articleless: bool,
    tar_articleless: bool,
    data1: u32,
    data2: u32,
    message_num: u16,
    action_id: Option<u32>,
) -> String {
    let mut s = raw.to_string();

    for tag in ["<user>", "<attacker>", "<caster>", "<entity>"] {
        s = replace_named_token(&s, tag, cas_name, cas_articleless);
    }

    let (player_name, target_name, player_articleless, target_articleless) =
        if subject_is_tar(message_num) {
            (tar_name, cas_name, tar_articleless, cas_articleless)
        } else {
            (cas_name, tar_name, cas_articleless, tar_articleless)
        };
    s = replace_named_token(&s, "<player>", player_name, player_articleless);
    s = replace_named_token(&s, "<target>", target_name, target_articleless);

    s = replace_named_token(&s, "<mob>", target_name, target_articleless);
    let amount = data1.to_string();
    for tag in ["<amount>", "<number>"] {
        s = s.replace(tag, &amount);
    }
    if s.contains("<number2>") {
        s = s.replace("<number2>", &data2.to_string());
    }
    let resolved_action_id = action_id.unwrap_or(data1);
    if s.contains("<skill>") {
        s = s.replace(
            "<skill>",
            &skill_name(message_num, data1, resolved_action_id),
        );
    }

    if s.contains("<spell>") {
        let name = ffxi_vocab::spell_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("spell #{resolved_action_id}"));
        s = s.replace("<spell>", &name);
    }
    if s.contains("<ability>") {
        s = s.replace("<ability>", &ability_name(resolved_action_id));
    }
    if s.contains("<item>") {
        let name = ffxi_vocab::item_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("item #{resolved_action_id}"));
        s = s.replace("<item>", &name);
    }
    if s.contains("<job>") {
        let name = ffxi_vocab::job_names::lookup(resolved_action_id as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("job #{resolved_action_id}"));
        s = s.replace("<job>", &name);
    }
    if s.contains("<status>") {
        let name = ffxi_vocab::status_names::lookup(data1 as u16)
            .map(str::to_string)
            .unwrap_or_else(|| format!("status #{data1}"));
        s = s.replace("<status>", &name);
    }

    if message_num == 253 {
        s = replace_marker_nth(&s, '#', 0, &data2.to_string());
        s = replace_marker_nth(&s, '#', 0, &data1.to_string());
    } else {
        s = replace_marker_all(&s, '#', &data1.to_string());
    }

    let x_value = if matches!(message_num, 38 | 310) {
        format_decimal_tenths(data2)
    } else {
        data2.to_string()
    };
    s = replace_marker_all(&s, 'X', &x_value);
    s
}

fn format_decimal_tenths(tenths: u32) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn replace_marker_all(src: &str, marker: char, value: &str) -> String {
    let mut out = String::with_capacity(src.len() + value.len());
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == marker && is_token_boundary(&chars, i) {
            out.push_str(value);
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }
    out
}

fn replace_marker_nth(src: &str, marker: char, n: usize, value: &str) -> String {
    let mut out = String::with_capacity(src.len() + value.len());
    let chars: Vec<char> = src.chars().collect();
    let mut seen = 0usize;
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == marker && is_token_boundary(&chars, i) {
            if seen == n {
                out.push_str(value);
                out.extend(chars[i + 1..].iter());
                return out;
            }
            seen += 1;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_token_boundary(chars: &[char], i: usize) -> bool {
    let left_ok = i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_';
    let right_ok = i + 1 == chars.len() || !chars[i + 1].is_alphanumeric() && chars[i + 1] != '_';
    left_ok && right_ok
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
        grid: None,
        custom_menu: false,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        choice_colors: Vec::new(),
        query_serial: 0,
    })
}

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

    let nums: Vec<i32> = (0..8)
        .map(|i| {
            let off = 76 + i * 4;
            i32::from_le_bytes(data[off..off + 4].try_into().unwrap())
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
        grid: None,
        custom_menu: false,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        choice_colors: Vec::new(),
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
        grid: None,
        custom_menu: false,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        choice_colors: Vec::new(),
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
/// `EventNum2` is the string table. 0x032 sets it to the char's zone and 0x033
/// has no such field at all (our decoder leaves it 0), so only 0x034 can
/// redirect it; a zero there means "same zone as the script".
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
        text_zone: if dialog.event_num2 != 0 {
            dialog.event_num2
        } else {
            dialog.event_num
        },
        unique_no: dialog.npc_id,
        act_index: dialog.act_index,
        event_id: dialog.event_para,
        params: dialog.nums,
        npc_name: None,
    })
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

/// Start the participant load that precedes an event, whether the server
/// started it on the player or an NPC did. Returns the trigger only when the
/// load cannot run, so the caller begins it at once. With every participant
/// present the load still holds the start pass, and the event tick begins it.
/// The longest a player-driven session holds a zone-in event for the viewer's arrival report.
/// The reference loaded for 30 to 45 s on a loaded host before its docking cutscene
/// (`docs/trial-goldens/zone-arrival-ferry-selbina-impl-cc-w-n4-20261213.json`).
const ZONE_IN_EVENT_HOLD_MAX: std::time::Duration = std::time::Duration::from_secs(75);

/// Whether the zone-in event of a 0x00A LOGIN still waits for the viewer's
/// [`AgentCommand::ZoneArrivalReady`]. A headless session never waits, and the wait ends at
/// [`ZONE_IN_EVENT_HOLD_MAX`].
fn hold_zone_in_event(
    event: Option<&decode::ZoneInEvent>,
    player_driven: bool,
    arrival_ready: bool,
    since: &mut Option<std::time::Instant>,
) -> bool {
    if event.is_none() || !player_driven || arrival_ready {
        return false;
    }
    since.get_or_insert_with(std::time::Instant::now).elapsed() < ZONE_IN_EVENT_HOLD_MAX
}

fn queue_event_actor_load(
    trigger: EventTrigger,
    dialog_session: &mut crate::event_dialog::DialogSession,
    pending_event_end: &[(u32, u16, u16)],
    self_act_index: Option<u16>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    event_actor_load: &mut Option<EventActorLoad>,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    event_tx: &EventSender,
) -> Option<EventTrigger> {
    if event_actor_load.is_some() || in_event(dialog_session, pending_event_end) {
        return Some(trigger);
    }
    let participants = dialog_session.event_participants(trigger.event_zone, trigger.event_id);
    let Some(own) = self_act_index else {
        return Some(trigger);
    };
    let now = std::time::Instant::now();
    let mut load = EventActorLoad::new(trigger, participants, now);
    if load.all_present(own, |index| entity_present(kind_cache, index)) {
        load.schedule_start_pass(now);
    }
    // The reference enters event mode on the trigger: it hid the compass and
    // clock within a second of `!cs 758`, while this load ran for six.
    cutscene.start(
        crate::event_dialog::agent_event_id(load.trigger.unique_no, load.trigger.event_id),
        event_tx,
    );
    *event_actor_load = Some(load);
    None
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
        let item_no = u16::from_le_bytes(row[4..6].try_into().unwrap());

        // The packet's ShopIndex is ignored: the retail client derives a row's
        // index from ShopItemOffsetIndex plus its position in the page
        // (research/XiPackets server 0x003C, GP_SHOP ShopIndex), and that index
        // is what c2s 0x083 SHOP_BUY sends back. A zero ItemNo is padding in a
        // short final page, but it still consumes its slot.
        let Ok(shop_index) = u8::try_from(offset_index as usize + i) else {
            break;
        };
        if item_no == 0 {
            continue;
        }
        rows.push(ShopItem {
            price: u32::from_le_bytes(row[0..4].try_into().unwrap()),
            item_no,
            shop_index,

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

/// Fold one 0x03C page into the open shop, placing its rows at their own
/// indices so a shop wider than a single packet lists in full. Rows past the
/// client's fixed table (`SHOP_TABLE_CAPACITY`) are dropped, as the retail
/// client's fixed-size array would.
/// vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp
fn merge_shop_page(shop: &mut ShopState, page: ShopListPage) {
    shop.offset_index = page.offset_index;
    shop.complete = page.last;
    for row in page.rows {
        if row.shop_index as usize >= crate::state::SHOP_TABLE_CAPACITY {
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

// GP_SERV_COMMAND_SHOP_SELL, vendor/server/src/map/packets/s2c/0x03d_shop_sell.h:
// Price u32, PropertyItemIndex u8, Type u8, padding u16, Count u32. LSB only emits it
// as the SHOP_SELL_REQ appraisal answer (Type = 0, 0x03d_shop_sell.cpp); a completed
// sale is announced via GP_SERV_COMMAND_MESSAGE + ITEM_SAME instead
// (0x085_shop_sell_set.cpp process). Returns (price, item_index, count) for an
// appraisal only; a Type = 1 completed-sale packet is not a price to confirm.
fn decode_shop_sell(data: &[u8]) -> Option<(u32, u8, u32)> {
    const BODY_LEN: usize = 12;
    // research/XiPackets server 0x003D Type: 0 = appraisal, 1 = sale.
    const TYPE_APPRAISAL: u8 = 0;
    if data.len() < BODY_LEN {
        return None;
    }
    if data[5] != TYPE_APPRAISAL {
        return None;
    }
    let price = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let item_index = data[4];
    let count = u32::from_le_bytes(data[8..12].try_into().unwrap());
    Some((price, item_index, count))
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
// returning 0 for permanent / already-expired / implausible values.
fn status_icon_expiry_unix(timestamp: u32, vana_now: u32, now_unix: u64) -> u32 {
    const NO_TIMER: u32 = 0x7FFF_FFFF;
    if timestamp == 0 || timestamp == NO_TIMER {
        return 0;
    }
    let remaining = timestamp.wrapping_sub(vana_now.wrapping_mul(60)) / 60;
    if remaining == 0 || remaining > kuluu_snapshot::MAX_STATUS_TIMER_SECS {
        return 0;
    }
    (now_unix + remaining as u64) as u32
}

fn decode_miscdata_status_icons(
    data: &[u8],
    vana_now: u32,
    now_unix: u64,
) -> Option<(Vec<u16>, Vec<u32>)> {
    const TYPE_OFFSET: usize = 0;
    const ICONS_OFFSET: usize = 4;
    const ICONS_COUNT: usize = 32;
    const ICONS_BYTES: usize = ICONS_COUNT * 2;
    const TS_OFFSET: usize = ICONS_OFFSET + ICONS_BYTES;
    const PLACEHOLDER: u16 = 0x00FF;
    // vendor/server/src/map/packets/s2c/0x063_miscdata_status_icons.h GP_SERV_COMMAND_MISCDATA::STATUS_ICONS
    const KIND_STATUS_ICONS: u16 = 0x0009;

    if data.len() < ICONS_OFFSET + ICONS_BYTES {
        return None;
    }
    let kind = u16::from_le_bytes(data[TYPE_OFFSET..TYPE_OFFSET + 2].try_into().unwrap());
    if kind != KIND_STATUS_ICONS {
        return None;
    }
    let mut icons = Vec::new();
    let mut expiries = Vec::new();
    for i in 0..ICONS_COUNT {
        let off = ICONS_OFFSET + i * 2;
        let icon = u16::from_le_bytes(data[off..off + 2].try_into().unwrap());
        if icon == PLACEHOLDER || icon == 0 {
            continue;
        }
        let ts_off = TS_OFFSET + i * 4;
        let timestamp = if data.len() >= ts_off + 4 {
            u32::from_le_bytes(data[ts_off..ts_off + 4].try_into().unwrap())
        } else {
            0
        };
        icons.push(icon);
        expiries.push(status_icon_expiry_unix(timestamp, vana_now, now_unix));
    }
    Some((icons, expiries))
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
    out
}

/// Attribute a VM frame to its speaker for the dialog header and chat. The
/// speaker's name is the one an event script last gave that actor (0xB5 case
/// 0), else the entity's own name. A speakerless frame (retail's no-speaker
/// lines) stays blank. An unresolvable index prints "???", retail's
/// missing-entity speaker (research/XiEvents/OpCodes/0x001D.md, Bead
/// kuluu-next-yxn4.13 notes).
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
    let Some(text) = dialog.prompt.as_ref() else {
        return;
    };
    let spans = if dialog.contains_item {
        event_speech_item_spans(text, &dialog.nums, items)
    } else {
        Vec::new()
    };
    let _ = event_tx.send(AgentEvent::ChatLine {
        line: ChatLine {
            spans,
            channel: ChatChannel::Say,
            sender: dialog.npc_name.clone().unwrap_or_default(),
            text: text.clone(),
            server_ts: 0,
            relation: None,
        },
    });
}

/// Split event speech around every item or key item it names, so the log
/// colours each name as the reference does
/// (docs/event-mines-opening-live-observations.json). The frame's text is
/// already substituted, so each name is found again by its wording: the
/// install's log name, else the built-in display name.
fn event_speech_item_spans(
    text: &str,
    nums: &[i32],
    items: &crate::event_dialog::ItemWording,
) -> Vec<crate::state::ChatSpan> {
    use crate::state::{ChatSpan, ChatSpanKind};
    let folded = text.to_ascii_lowercase();
    let mut found: Vec<(usize, usize, ChatSpanKind)> = Vec::new();
    // Id 0 names no item. Without this filter, a zero parameter matched the
    // closing full stop of Azette's license line and coloured it as an item.
    for id in nums
        .iter()
        .filter_map(|&n| u16::try_from(n).ok())
        .filter(|&id| id != 0)
    {
        let names = [
            (items.item_log_name(id), ChatSpanKind::Item),
            (
                ffxi_vocab::item_names::lookup(id).map(str::to_string),
                ChatSpanKind::Item,
            ),
            (items.key_item_name(id), ChatSpanKind::KeyItem),
        ];
        let hit = names.into_iter().find_map(|(name, kind)| {
            let name = name.filter(|n| !n.is_empty())?;
            let lower = name.to_ascii_lowercase();
            let at = folded.match_indices(&lower).map(|(at, _)| at).find(|&at| {
                !found
                    .iter()
                    .any(|&(start, len, _)| at < start + len && start < at + lower.len())
            })?;
            Some((at, lower.len(), kind))
        });
        found.extend(hit);
    }
    if found.is_empty() {
        return Vec::new();
    }
    found.sort_by_key(|&(at, _, _)| at);
    let mut spans = Vec::new();
    let mut cursor = 0;
    for (at, len, kind) in found {
        if at > cursor {
            spans.push(ChatSpan {
                text: text[cursor..at].to_string(),
                kind: ChatSpanKind::Text,
            });
        }
        spans.push(ChatSpan {
            text: text[at..at + len].to_string(),
            kind,
        });
        cursor = at + len;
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
    let bytes: [u8; 4] = data.get(0..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes) & ffxi_proto::map::eventucoff_mode::MODE_MASK)
}

/// s2c 0x052 EVENTUCOFF releases the client from an event user-control lock
/// (vendor/server/src/map/packets/s2c/0x052_eventucoff.h GP_SERV_COMMAND_EVENTUCOFF_MODE). CancelEvent
/// arrives only after the server already dropped the event (release()/skipEvent
/// call endCurrentEvent — vendor/server/src/map/lua/lua_base_entity.cpp CLuaBaseEntity::release,
/// vendor/server/src/map/entities/char_entity.cpp CCharEntity::skipEvent), so no 0x05B goes
/// back; the local event state is dropped instead. Fishing release = a rejected
/// cast (no rod / bait / fishing spot) or the end of fishing. EventRecvPending —
/// the ack after every processed 0x05B (0x05b_eventend.cpp GP_CLI_COMMAND_EVENTEND::process) — must NOT clear
/// anything: a chained event's 0x032 trigger can precede it.
fn handle_eventucoff(
    data: &[u8],
    pending_event_end: &mut Vec<(u32, u16, u16)>,
    cutscene: &mut crate::event_dialog::CutsceneScope,
    event_tx: &EventSender,
) {
    match eventucoff_mode_of(data) {
        Some(ffxi_proto::map::eventucoff_mode::FISHING) => {
            let _ = event_tx.send(AgentEvent::FishingEnded);
        }
        Some(ffxi_proto::map::eventucoff_mode::CANCEL_EVENT) => {
            pending_event_end.clear();
            cutscene.end(crate::event_dialog::EventSessionExit::Cancelled, event_tx);
            let _ = event_tx.send(AgentEvent::EventEnded);
        }
        _ => {}
    }
}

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
    let sender = if is_no_speaker_chat_kind(kind) {
        String::new()
    } else {
        trim_nul_string(&data[4..PREFIX])
    };
    let mut text = decode_chat_text(&data[PREFIX..], names);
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
    })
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

// Server customMenu prompt (home point Set/Yes/No, quest confirmations, …):
// GP_SERV_COMMAND_CHAT_STD with type MESSAGE_GMPROMPT and sender name
// `_CUSTOM_MENU`, message = quoted-concat `"Title""Opt1""Opt2"…`
// (vendor/server/src/map/lua/lua_base_entity.cpp CLuaBaseEntity::customMenu customMenu +
// luautils.cpp SetCustomMenuContext). The reply round-trips as a
// `_CUSTOM_MENU` tell the server routes to HandleCustomMenu
// (0x0b6_chat_name.cpp GP_CLI_COMMAND_CHAT_NAME::process).
const CUSTOM_MENU_SENDER: &str = "_CUSTOM_MENU";
const MESSAGE_GMPROMPT: u8 = 12; // vendor/server/src/map/enums/chat_message_type.h
                                 // HandleCustomMenu (luautils.cpp) extracts the result after this marker and
                                 // drops the trailing `)`; the "Canceled." payload takes the onCancelled branch
                                 // (luautils.cpp HandleCustomMenu NA).
const CUSTOM_MENU_RESULT_MARKER: &str = ": Result (";
const CUSTOM_MENU_CANCEL: &str = "Canceled.";

/// Decode a customMenu prompt from a chat-std body, returning `(title, options)`.
/// `None` for any non-customMenu chat so the caller falls back to a plain line.
fn decode_custom_menu(
    data: &[u8],
    names: &impl ffxi_proto::autotranslate::NameResolver,
) -> Option<(String, Vec<String>)> {
    const PREFIX: usize = 4 + 15;
    if data.len() < PREFIX || data[0] != MESSAGE_GMPROMPT {
        return None;
    }
    if trim_nul_string(&data[4..PREFIX]) != CUSTOM_MENU_SENDER {
        return None;
    }
    let text = decode_chat_text(&data[PREFIX..], names);
    let mut parts = parse_quoted_concat(&text).into_iter();
    let title = parts.next()?;
    Some((title, parts.collect()))
}

/// Split the server's `"a""b""c"` quoted-concatenation into its segments.
fn parse_quoted_concat(s: &str) -> Vec<String> {
    s.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// The `_CUSTOM_MENU` tell body the server's HandleCustomMenu parser expects:
/// retail's `GMTELL(name): Question(title): Result (option)`. The option (or the
/// "Canceled." sentinel) must be the final token so the server's trailing-`)`
/// strip recovers it exactly.
fn custom_menu_reply(player: &str, title: &str, option: Option<&str>) -> String {
    let result = option.unwrap_or(CUSTOM_MENU_CANCEL);
    format!("GMTELL({player}): Question({title}){CUSTOM_MENU_RESULT_MARKER}{result})")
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
    let sent = utf8_prefix_within(text, CHAT_TEXT_MAX_BYTES);
    if sent.len() < text.len() {
        let _ = event_tx.send(AgentEvent::Error {
            message: format!(
                "message truncated to {} of {} characters ({CHAT_TEXT_MAX_BYTES}-byte limit)",
                sent.chars().count(),
                text.chars().count()
            ),
        });
    }
}

fn decode_chat_text(bytes: &[u8], names: &impl ffxi_proto::autotranslate::NameResolver) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    ffxi_proto::autotranslate::decode_with(&bytes[..end], names)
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

/// Runs one player search off the session loop and publishes its rows or
/// its failure under the caller's revision. A Current Area search reads the
/// zone the session is in as the request leaves, unless `zones` names one; a
/// zone the query field cannot hold, or a region query longer than the
/// observed frame, fails without a request.
fn spawn_player_search(
    event_tx: &EventSender,
    endpoint: crate::search_client::SearchEndpoint,
    revision: u64,
    scope: kuluu_snapshot::PlayerSearchScope,
    filter: ffxi_proto::search::PlayerSearchFilter,
    zone: u16,
    zones: Vec<u16>,
    name: Option<String>,
) {
    use ffxi_proto::search::PlayerSearchRequest;
    use kuluu_snapshot::PlayerSearchScope;
    let request = match scope {
        PlayerSearchScope::CurrentArea => {
            PlayerSearchRequest::area_filtered(zones.first().copied().unwrap_or(zone), filter)
        }
        PlayerSearchScope::World => Some(match name {
            Some(name) => PlayerSearchRequest::Name(name),
            None => PlayerSearchRequest::World,
        }),
        PlayerSearchScope::AllAreas => Some(PlayerSearchRequest::WorldMenu),
        PlayerSearchScope::Region => {
            Some(PlayerSearchRequest::Zones(zones)).filter(PlayerSearchRequest::fits_frame)
        }
    };
    let Some(request) = request else {
        tracing::warn!(
            zone,
            "player search: no observed condition encoding for this query"
        );
        let _ = event_tx.send(AgentEvent::PlayerSearchUnavailable { revision, scope });
        return;
    };
    let event_tx = event_tx.clone();
    tokio::spawn(async move {
        let event = match crate::search_client::player_search(&endpoint, request).await {
            Ok(page) => {
                tracing::info!(revision, total = page.total, "player search answered");
                AgentEvent::PlayerSearchResults {
                    revision,
                    scope,
                    total: page.total,
                    players: page.players,
                }
            }
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), revision, "player search unavailable");
                AgentEvent::PlayerSearchUnavailable { revision, scope }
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

/// Send the lookup's in-flight Query. A failed send moves on to any waiting
/// name; with none left, the check fails instead of pending forever.
async fn send_recipient_query(
    map: &mut MapClient,
    lookup: &mut crate::delivery_box::RecipientLookup,
    mut name: String,
    sub_seq: &mut u16,
    server_last_seq: u16,
    event_tx: &EventSender,
) {
    loop {
        let op = crate::state::DeliveryBoxOp::Query { recipient: name };
        if send_pbx(map, &op, sub_seq, server_last_seq, event_tx).await {
            return;
        }
        match lookup.send_failed(std::time::Instant::now()) {
            Some(next) => name = next,
            None => {
                let _ = event_tx.send(AgentEvent::DeliveryBoxUpdated {
                    box_no: crate::state::DeliveryBoxNo::Outgoing,
                    update: crate::state::DeliveryBoxUpdate::RecipientCheck {
                        ok: false,
                        same_account: false,
                    },
                });
                return;
            }
        }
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
        in_mog_house: attrs.moghouse_flg != 0,
    }
}

#[allow(clippy::too_many_arguments)]
async fn send_mog_house_exit(
    map: &mut MapClient,
    kind: crate::state::MogHouseExit,
    self_pos: Position,
    self_act_index: Option<u16>,
    sub_seq: &mut u16,
    server_last_seq: u16,
    pending_maprect: &mut Option<(std::time::Instant, u32)>,
    event_tx: &EventSender,
) {
    let Some(act_index) = self_act_index else {
        let _ = event_tx.send(AgentEvent::Error {
            message: "MogHouseExit before self ActIndex known".into(),
        });
        return;
    };
    let (exit_bit, exit_mode) = kind.wire_pair();
    tracing::info!(
        ?kind,
        exit_bit,
        exit_mode,
        pos = format!(
            "({:.2},{:.2},{:.2})",
            self_pos.pos.x, self_pos.pos.y, self_pos.pos.z,
        ),
        "sending 0x05E MAPRECT (zmrq mog-house exit)",
    );
    let payload = build_subpacket_maprect_mh_exit(
        *sub_seq,
        exit_bit,
        exit_mode,
        self_pos.pos.x,
        self_pos.pos.y,
        self_pos.pos.z,
        act_index,
    );
    *sub_seq = sub_seq.wrapping_add(1);
    if let Err(e) = map
        .send_encrypted(&payload, datagram_header_id(*sub_seq), server_last_seq)
        .await
    {
        tracing::warn!(error = %e, "mog-house exit MAPRECT send failed");
        let _ = event_tx.send(AgentEvent::Error {
            message: format!("MogHouseExit send: {e}"),
        });
    } else {
        *pending_maprect = Some((std::time::Instant::now(), ZMRQ_LE));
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

// Encode a self-targeted cursor as no head-look target.
fn face_target_for(target_index: u16, self_act_index: Option<u16>) -> u16 {
    if target_index == 0 || Some(target_index) == self_act_index {
        0
    } else {
        target_index
    }
}

pub const SESSION_TICK_PERIOD: std::time::Duration = std::time::Duration::from_millis(100);

/// Period of the event VM clock. A timed wait ends on a tick: at the session
/// period each 0.5 s narration wait took 0.7 s.
pub(crate) const EVENT_TICK_PERIOD: std::time::Duration =
    std::time::Duration::from_nanos(33_333_333);

/// Delay of the first participant request after the trigger, and the step
/// until the session sets the send interval. The reference sent one request
/// per periodic datagram, a 0.41 s median on a lightly loaded server
/// (docs/event-gate-request-pacing-survey-131d-w481-20261208.json).
const EVENT_ACTOR_STEP_PERIOD: std::time::Duration = std::time::Duration::from_millis(410);

/// Cost of one present participant the walk passes between two requests.
/// Mog Garden event 2047 has 51 present participants between the player and
/// index 9. The reference took 25 and 36 event frames for that pass
/// (docs/event-gate-request-pacing-retrial-survey-131d-w487-20261208.json,
/// docs/event-gate-request-pacing-survey-131d-w481-20261208.json), about 0.6
/// frame each. Three-participant passes there cost 0 and 12 frames, so the
/// cost is not uniform; this fits the one long pass.
const EVENT_PRESENT_PASS_COST: std::time::Duration =
    std::time::Duration::from_nanos(33_333_333 * 3 / 5);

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
    /// When the start pass ends, if every participant was present at the
    /// trigger. The load is not ready before then.
    start_at: Option<std::time::Instant>,
    /// Spacing of requests: the interval of the periodic datagram, which
    /// each request takes the place of.
    period: std::time::Duration,
}

impl EventActorLoad {
    fn new(trigger: EventTrigger, participants: Vec<Option<u16>>, now: std::time::Instant) -> Self {
        Self {
            trigger,
            participants,
            // The reference sent its first request 0.41 s after the trigger
            // (docs/event-gate-request-pacing-retrial-survey-131d-w483-20261208.json).
            next_at: now + EVENT_ACTOR_STEP_PERIOD,
            cursor: 0,
            start_at: None,
            period: EVENT_ACTOR_STEP_PERIOD,
        }
    }

    fn set_step_period(&mut self, period: std::time::Duration) {
        self.period = period;
    }

    /// Holds the start for the pass the reference runs even when every
    /// participant is loaded: one frame plus one per participant. `!cs 205`
    /// in zone 102 started its VM on frame 4 after s2c 0x032, with
    /// participants flagged on frames 2 and 3
    /// (docs/event-vm-trace-cs205-implement-0013-w2-20261212.json,
    /// `reference_warm_frames_after_0x032`). The per-participant frame is
    /// fitted to that one count.
    fn schedule_start_pass(&mut self, now: std::time::Instant) {
        self.start_at = Some(now + EVENT_TICK_PERIOD * (1 + self.participants.len() as u32));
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
            return match self.start_at {
                Some(start_at) if now < start_at => EventLoadStep::Waiting,
                _ => EventLoadStep::Ready,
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

/// Displacement since the last position packet that sends one ahead of the
/// periodic datagram: a teleport or knockback, not walking. Running covers
/// about 2.05 yalm between the reference's packets
/// (docs/terrain-corner-packet-cadence-impl-cc-w-z-20261213.json), mounts more.
const MOVE_BIG_JUMP_YALMS: f32 = 6.0;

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

/// Whether this tick sends a position update. The reference sends one on
/// every periodic datagram, moving or still, 12 frames (0.41 s) apart, and a
/// turn does not send early. Only a jump far past walking pace goes ahead of
/// the datagram.
fn should_emit_pos(pos_delta_yalms: f32, keepalive_due: bool) -> bool {
    pos_delta_yalms > MOVE_BIG_JUMP_YALMS || keepalive_due
}

/// The name every surface shows for an entity. Names on the wire and in the
/// zone name tables join words with underscores ('Forest_Hare'); the
/// reference shows 'Forest Hare' in the nameplate, Target box and pet box
/// (kuluu-next-f6s0.22.3.1).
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
/// Retail never times a dialog out, so the grace timer exists only to unpin an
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
        look: None,
        npc_state: None,
        char_flags: None,
        status: 0,
        mount_id: None,
        monstrosity: None,
        job_master_display: None,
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
