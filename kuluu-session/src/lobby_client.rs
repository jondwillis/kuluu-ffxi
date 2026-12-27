use anyhow::{bail, Context, Result};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::watch,
};

use ffxi_proto::login::{
    expansion_display, feature_display, lobby_error, CLIENT_VER_ENV, IXFF_TERMINATOR,
    LSB_CLIENT_VER,
};

use crate::auth_client::{AuthSession, LOBBY_AUTH_CODE_LEN};
use crate::lobby_wire::{LobbyWire, SELECT_DLL_HASH_INDEX};

mod kept_login;
#[cfg(test)]
mod sign_in_tests;

use kept_login::KeptSlot;

const DATA_CHARLIST_SIZE: usize = 0x148;

const IXFF_HEADER_SIZE: usize = 28;

const DATA_CMD_CHAR_LIST: u8 = 0xA1;
/// Opens a new data connection with the session hash and no account. LSB
/// registers the connection from it, so a later 0x1F on the view connection
/// finds it (docs/lobby-provider.md).
const DATA_CMD_HELLO: u8 = 0xFE;
const DATA_CMD_HANDOFF: u8 = 0xA2;

// vendor/server/src/login/view_session.cpp view_session::read_func, the
// VIEW_CMD_SELECT branch's ack on the data socket.
const DATA_RESP_SELECT_ACK: u8 = 0x02;
// vendor/server/src/login/view_session.cpp view_session::read_func, the 0x1F
// branch: it asks on the data socket for the 0xA1.
const DATA_REQ_CHAR_LIST: u8 = 0x01;
/// The size of each of those data-socket messages from the server.
const DATA_SERVER_MESSAGE_SIZE: usize = 5;
// vendor/server/src/login/data_session.cpp data_session::read_func uList[0]
const DATA_RESP_CHAR_LIST: u8 = 0x03;

/// Capability marker + word in bytes [2..10) of the 0xA1 char-list response.
/// vendor/server/src/login/data_session.cpp zero-inits `uList[500]` and only
/// writes [0], [1] and entries at 16*(i+1), so vanilla LSB always sends zeros
/// here; a patched build stamps KULUU_CAP_KEY plus the caps it honors.
const CAP_KEY_OFFSET: usize = 2;
const CAP_WORD_OFFSET: usize = 6;

const KULUU_CAP_KEY: u32 = 867309;
pub const CAP_SKIP_INTRO_CS: u32 = 1 << 0;

// Unverified lead (research/XiPackets/lobby/C2S_0x0026_RequestLobbyLogin.md):
// is this the reference's first lobby packet? Server contract:
// vendor/server/src/login/view_session.cpp view_session::read_func case 0x26
// reads only versionCode from it. The header's identifer is
// whatever the session's LobbyWire seals in.
const VIEW_CMD_LOBBY_LOGIN: u32 = 0x26;
const LOBBY_LOGIN_PACKET_SIZE: usize = 0x98;
const LOBBY_LOGIN_CLIENT_CODE_OFFSET: usize = 0x2C;
const LOBBY_LOGIN_AUTH_CODE_OFFSET: usize = 0x34;
const LOBBY_LOGIN_VERSION_OFFSET: usize = 0x74;
const LOBBY_LOGIN_VERSION_LEN: usize = 16;
const LOBBY_LOGIN_EXCODE_OFFSET: usize = 0x84;
/// client_code[0] as the XiPackets capture of an English client shows it; the
/// doc describes it as language plus a first-launch render flag, 3 or 5.
const LOBBY_LOGIN_CLIENT_CODE_ENGLISH: u8 = 5;

// research/XiPackets/lobby/S2C_0x0005_ResponseKey.md
const VIEW_RESP_KEY: u32 = 0x05;
const KEY_PACKET_SIZE: usize = 0x28;
const KEY_OFFSET: usize = 0x1C;
const KEY_EXCODE_SERVER_OFFSET: usize = 0x20;
const KEY_EXCODE_SERVER2_OFFSET: usize = 0x24;
// vendor/server/src/login/login_helpers.cpp generateErrorMessage
const VIEW_ERROR_CODE_OFFSET: usize = 0x20;

const VIEW_CMD_SELECT: u32 = 0x07;

const VIEW_CMD_DELETE_CHAR: u32 = 0x14;

const VIEW_CMD_REGISTER_CHAR: u32 = 0x21;

const VIEW_CMD_NAME_CHECK: u32 = 0x22;

const VIEW_CMD_RENAME: u32 = 0x28;

// docs/lobby-login-bytes.md: 0x1F and 0x24 carry the passwd at 0x1C.
const VIEW_CMD_PLAYER_DATA: u32 = 0x1F;

// docs/lobby-provider.md: the world list request and its reply.
const VIEW_CMD_WORLD_LIST: u32 = 0x24;
const VIEW_RESP_WORLD_LIST: u32 = 0x23;
const WORLD_LIST_REQUEST_SIZE: u32 = 0x2C;
const WORLD_LIST_PASSWD_OFFSET: usize = 0x1C;
const WORLD_COUNT_OFFSET: usize = 0x1C;
const WORLD_ENTRIES_OFFSET: usize = 0x20;
const WORLD_ENTRY_SIZE: usize = 0x14;
const WORLD_NAME_LEN: usize = 16;

const VIEW_RESP_NEXT_LOGIN: u32 = 0x0B;

const NEXT_LOGIN_PACKET_SIZE: u32 = 0x48;

const LOBBY_IO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// How long a kept data connection may take to answer the 0x1F. A connection that died
/// without a close (sleep, another network) never answers, and the player waits for the
/// sign-in that follows.
const KEPT_REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// The 0xFE and the 0x1F use different connections, so the server can read the
/// 0x1F first and refuse it. A refusal leaves the view connection usable.
const HELLO_RETRY_WAIT: std::time::Duration = std::time::Duration::from_millis(150);
const HELLO_RETRIES: u32 = 20;

async fn lobby_io<T>(
    step: &'static str,
    fut: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    match tokio::time::timeout(LOBBY_IO_TIMEOUT, fut).await {
        Ok(inner) => inner,
        Err(_elapsed) => {
            tracing::warn!(
                step,
                secs = LOBBY_IO_TIMEOUT.as_secs(),
                "lobby step timed out waiting for server"
            );
            Err(LobbyTimedOut {
                step,
                secs: LOBBY_IO_TIMEOUT.as_secs(),
            }
            .into())
        }
    }
}

/// A lobby step got no answer in time. The reference shows this as
/// FFXI-3113 ("Protocol time out error.").
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("lobby {step}: server did not respond within {secs}s")]
pub struct LobbyTimedOut {
    pub step: &'static str,
    pub secs: u64,
}

/// Whether the data connection already served a map handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DataConnection {
    New,
    Kept,
}

#[derive(Debug, Clone)]
pub struct CharListEntry {
    pub content_id: u32,
    pub char_id_main: u16,
    pub world_id: u8,
    pub char_id_extra: u8,
}

#[derive(Debug, Clone)]
pub struct CharList {
    pub characters: Vec<CharListEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharSlot {
    /// Position in the account roster, including unoccupied content IDs.
    pub roster_index: usize,
    pub char_id: u32,
    /// The roster entry's `ffxi_id_world`, the id the character has on its world.
    pub world_char_id: u16,
    pub name: String,
    /// The world the character is on, as the lobby names it.
    pub world_name: String,
    pub status: u16,

    pub race: u8,

    pub face: u8,

    pub head: u16,
    pub body: u16,
    pub hands: u16,
    pub legs: u16,
    pub feet: u16,
    pub main: u16,
    pub sub: u16,
    pub ranged: u16,

    pub zone_id: u16,
    /// Main job id, 1 for Warrior; 0 when the lobby sends none.
    pub main_job: u8,
    pub main_job_level: u8,
    /// The lobby asks for a new name before this character can log in.
    pub rename_required: bool,
    /// The character can use the race change service.
    pub race_change: bool,
}

#[derive(Debug, Clone)]
pub struct MapHandoff {
    pub char_id: u32,
    pub character_name: String,
    /// The selected character's world name; empty when the roster lacks it.
    pub world_name: String,
    pub server_ip: u32,
    pub server_port: u16,

    pub session_key_seed: [u8; 20],
    pub login: LoginMasks,
}

/// The request a sign-in waits on, in the order it sends them
/// (docs/lobby-progress-bar-fill-20261226.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SignInStep {
    /// The 0x26, answered by the 0x05.
    #[default]
    Connection,
    /// The 0x1F, answered on the data connection, then the 0xA1, answered by
    /// the character list and the view roster.
    PlayerData,
    /// The 0x24, answered by the 0x23 world list.
    ServerData,
}

pub struct LobbyClient {
    pub host: String,
    pub data_port: u16,
    pub view_port: u16,
    /// versionCode for the 0x26; `None` resolves [`client_version_code`] at
    /// open time.
    /// vendor/server/src/login/view_session.cpp
    pub version_code: Option<String>,
    /// excode_client for the 0x26; `None` resolves [`client_excode_client`] at
    /// open time.
    /// vendor/server/src/login/view_session.cpp
    pub excode_client: Option<u16>,
    /// FFXiMain.dll checksum the 0x07 select reports; `None` reads the
    /// resolved install at open time through [`client_file_sum`].
    pub file_sum: Option<u32>,
    kept: KeptSlot,
    step: watch::Sender<SignInStep>,
}

/// S2C 0x05: the lobby admitted the client version; the bitmasks say which
/// expansions the server serves and which account features are on.
/// vendor/server/src/login/view_session.cpp
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LobbyKey {
    pub key: u32,
    /// uint32 on the wire; LSB fills the low half from a uint16 bitmask.
    pub excode_server: u32,
    pub excode_server2: u32,
}

/// The bit positions checked at sign-in for a registered expansion that is
/// not installed. Bits 5 to 10 (the add-on scenarios) never raise the notice
/// (docs/lobby-expansion-notices-research-20261202.md).
const NOTICE_BITS: u32 = 0x381F;

/// What one lobby login established about the account and this install. The
/// character list, the title screen and the search comment all read it from
/// here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoginMasks {
    /// The S2C 0x05 reply: the account's expansion and feature words.
    pub server: LobbyKey,
    /// The installed expansion mask the C2S 0x26 advertised.
    pub installed: u32,
}

impl LoginMasks {
    /// Whether the account has an expansion that the install lacks and that
    /// the sign-in notice reports.
    pub fn expansion_notice_due(&self) -> bool {
        self.server.excode_server & !self.installed & NOTICE_BITS != 0
    }
}

/// The expansions an excode bitmask names, in either direction: the client's
/// own C2S 0x26 mask and the server's S2C 0x05 reply share the
/// vendor/server/src/login/login_helpers.h EXPANSION_DISPLAY layout. Bits LSB
/// has no name for are dropped, so a ROM that predates the enum reads as
/// nothing rather than as UNUSED_EXPANSION_1.
fn expansion_names(mask: u32) -> Vec<&'static str> {
    expansion_display::NAMES
        .iter()
        .filter(|(bit, name)| mask & u32::from(*bit) != 0 && !name.starts_with("UNUSED_"))
        .map(|(_, name)| *name)
        .collect()
}

impl LobbyKey {
    pub fn expansion_names(&self) -> Vec<&'static str> {
        expansion_names(self.excode_server)
    }

    pub fn feature_names(&self) -> Vec<&'static str> {
        feature_display::NAMES
            .iter()
            .filter(|(bit, name)| {
                self.excode_server2 & u32::from(*bit) != 0 && !name.starts_with("UNUSED_")
            })
            .map(|(_, name)| *name)
            .collect()
    }
}

/// The patch stamp the 0x26 versionCode carries: [`CLIENT_VER_ENV`], else the
/// install `ffxi_dat::install::resolve` names, else the vendored pin (a
/// session with no install is not a client the lobby can judge, and the pin
/// keeps a DAT-less agent session reachable).
/// vendor/server/src/login/view_session.cpp
pub fn client_version_code() -> String {
    if let Some(v) = std::env::var(CLIENT_VER_ENV)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    {
        if v.len() >= ffxi_proto::login::CLIENT_VER_ERA_LEN {
            return v;
        }
        tracing::warn!(
            value = %v,
            "{CLIENT_VER_ENV} is shorter than the {} bytes the lobby compares; ignoring it",
            ffxi_proto::login::CLIENT_VER_ERA_LEN
        );
    }
    let root = ffxi_dat::install::resolve().ok().map(|r| r.path);
    match root.and_then(|r| ffxi_dat::client_profile::patch_version_at(&r)) {
        Some(stamp) => stamp,
        None => {
            tracing::warn!(
                pin = LSB_CLIENT_VER,
                "no FFXI install to read a patch stamp from; the lobby login carries the LSB pin"
            );
            LSB_CLIENT_VER.to_string()
        }
    }
}

/// The `FFXiMain.dll` checksum of the install `ffxi_dat::install::resolve`
/// names, which a PlayOnline lobby session reports in its 0x07 select.
pub fn client_file_sum() -> Option<u32> {
    let root = ffxi_dat::install::resolve().ok()?.path;
    let sum = ffxi_dat::client_profile::ffximain_file_sum_at(&root);
    match sum {
        Some(sum) => tracing::info!(
            file_sum = format_args!("{sum:#010x}"),
            root = %root.display(),
            "lobby: FFXiMain.dll checksum computed"
        ),
        None => tracing::warn!(root = %root.display(), "lobby: FFXiMain.dll is unreadable"),
    }
    sum
}

fn choose_excode_client(probed: Option<u16>) -> u16 {
    probed.unwrap_or(expansion_display::ALL_KNOWN)
}

/// The excode_client bitmask the 0x26 advertises
/// (unverified lead: research/XiPackets/lobby/C2S_0x0026_RequestLobbyLogin.md
/// excode_client): the expansions the install `ffxi_dat::install::resolve`
/// names actually ships, else every expansion LSB knows. Server contract: the
/// fallback cannot cost a login here, since
/// vendor/server/src/login/view_session.cpp view_session::read_func reads only
/// versionCode out of the 0x26. Unverified lead: does the retail service judge
/// the client by it?
pub fn client_excode_client() -> u16 {
    let root = ffxi_dat::install::resolve().ok().map(|r| r.path);
    let probed = root.as_deref().and_then(ffxi_dat::excode_client_at);
    let mask = choose_excode_client(probed);
    let source = match (&root, probed) {
        (Some(root), Some(_)) => format!("ROM inventory of {}", root.display()),
        (Some(root), None) => format!("full known set: {} has no FTABLE.DAT", root.display()),
        (None, _) => "full known set: no FFXI install resolved".to_string(),
    };
    tracing::info!(
        excode_client = format_args!("{mask:#06x}"),
        expansions = ?expansion_names(u32::from(mask)),
        source,
        "lobby: 0x26 excode_client chosen"
    );
    mask
}

pub struct LobbyHandle {
    view: TcpStream,
    data: TcpStream,

    chars: Vec<CharSlot>,
    /// Every chr_info2 slot, populated or not: the account's content IDs.
    content_ids: usize,
    /// The content ID of the first empty slot, which creation fills. LSB
    /// sends 0 for its empty slots.
    create_content_id: u32,
    wire: LobbyWire,
    server_caps: u32,
    login: LoginMasks,
    auth: AuthSession,
    kept: KeptSlot,
    /// The account whose sign-in a successful select keeps.
    keep_for: Option<String>,
}

/// A world the 0x23 list offers for a new character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbyWorld {
    pub id: u32,
    pub name: String,
}

/// What the 0x22 name check on a live lobby handle produced.
pub enum NameCheckOutcome {
    /// The server holds the name for the next [`LobbyHandle::register_character`].
    Passed(LobbyHandle),
    /// The server refused the name, world or pass. The handle stays open.
    Refused {
        handle: LobbyHandle,
        refusal: LobbyRefusal,
    },
}

/// What a character creation on a live lobby handle produced.
pub enum CharCreateOutcome {
    /// The character exists and the handle holds the refreshed roster.
    Created(LobbyHandle),
    /// The server refused the name. The handle stays open for another try.
    NameRefused {
        handle: LobbyHandle,
        refusal: LobbyRefusal,
    },
}

/// What a rename on a live lobby handle produced.
pub enum RenameOutcome {
    /// The server renamed the character and the handle holds the refreshed
    /// roster.
    Renamed(LobbyHandle),
    /// The server refused the name. The handle stays open.
    Refused {
        handle: LobbyHandle,
        refusal: LobbyRefusal,
    },
}

/// The populated characters among chr_info2 slots, the slot count, and the
/// content ID of the first unused slot. An unused content ID arrives as a slot
/// with char id 0 or a blank name.
fn roster(slots: Vec<CharSlot>) -> (Vec<CharSlot>, usize, u32) {
    let content_ids = slots.len();
    let (chars, unused): (Vec<_>, Vec<_>) = slots
        .into_iter()
        .partition(|s| s.char_id != 0 && !s.name.starts_with(' '));
    let create_content_id = unused.first().map_or(0, |s| s.char_id);
    (chars, content_ids, create_content_id)
}

impl LobbyHandle {
    pub fn chars(&self) -> &[CharSlot] {
        &self.chars
    }

    /// Content IDs on the account that hold no character.
    pub fn unused_content_ids(&self) -> usize {
        self.content_ids.saturating_sub(self.chars.len())
    }

    /// Every content ID on the account, used or not.
    pub fn content_ids(&self) -> usize {
        self.content_ids
    }

    pub fn key(&self) -> LobbyKey {
        self.login.server
    }

    pub fn login_masks(&self) -> LoginMasks {
        self.login
    }

    /// Caps word echoed by this lobby connection's char-list reply. Zero until
    /// (and unless) the server stamps KULUU_CAP_KEY; the value does not carry
    /// across connections, so a server switch can't serve stale caps.
    pub fn server_caps(&self) -> u32 {
        self.server_caps
    }

    pub fn supports_skip_intro_cs(&self) -> bool {
        self.server_caps & CAP_SKIP_INTRO_CS != 0
    }

    /// The worlds a new character can be created on.
    pub async fn world_list(&mut self) -> Result<Vec<LobbyWorld>> {
        request_world_list(&mut self.view, &mut self.wire).await
    }

    /// Sends the 0x22 check of the name, world and Gold World Pass. A refusal
    /// hands this handle back, so the caller can submit again on the same
    /// lobby session.
    pub async fn check_name(mut self, spec: &CharCreateSpec) -> Result<NameCheckOutcome> {
        let name_check = build_view_name_check(self.create_content_id, spec, &mut self.wire);
        self.view.write_all(&name_check).await?;
        self.view.flush().await?;
        tracing::debug!(name = %spec.name, "lobby handle: 0x22 name check sent");
        match read_create_reply(&mut self.view, "name check").await {
            Ok(()) => {}
            Err(err) => {
                if let Some(refusal) = LobbyRefusal::of(&err) {
                    tracing::info!(code = refusal.code, name = %spec.name, "lobby handle: name refused");
                    // LSB steps its key counter on an error reply to 0x22
                    // (view_session.cpp stepsKeyOnError).
                    self.wire.on_key_advancing_reply();
                    return Ok(NameCheckOutcome::Refused {
                        handle: self,
                        refusal,
                    });
                }
                return Err(err.context("0x22 name check response"));
            }
        }
        self.wire.on_key_advancing_reply();
        Ok(NameCheckOutcome::Passed(self))
    }

    /// Registers the character whose name [`Self::check_name`] passed and
    /// refreshes the roster.
    pub async fn register_character(
        mut self,
        auth: &AuthSession,
        spec: &CharCreateSpec,
    ) -> Result<Self> {
        let skip_intro_cs = spec.skip_intro_cs & u8::from(self.supports_skip_intro_cs());
        if spec.skip_intro_cs != 0 && !self.supports_skip_intro_cs() {
            tracing::warn!(
                "server did not advertise CAP_SKIP_INTRO_CS; register sent without the skip flag"
            );
        }
        let register_char =
            build_view_register_char(self.create_content_id, spec, skip_intro_cs, &mut self.wire);
        self.view.write_all(&register_char).await?;
        self.view.flush().await?;
        tracing::debug!(
            race = spec.race,
            job = spec.job,
            nation = spec.nation,
            size = spec.size,
            face = spec.face,
            skip_intro_cs = skip_intro_cs != 0,
            "lobby handle: 0x21 register sent"
        );
        read_create_reply(&mut self.view, "register character")
            .await
            .context("0x21 register character response")?;
        self.wire.on_key_advancing_reply();

        let req_a1 = build_data_a1(auth.account_id, 0, &self.wire.data_identifier());
        self.data.write_all(&req_a1).await?;
        self.data.flush().await?;

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, caps) = read_data_charlist(&mut self.data)
            .await
            .context("reading 0xA1 char-list refresh after create")?;
        self.server_caps = caps;
        let slots = parse_view_chr_info2(&mut self.view)
            .await
            .context("reading chr_info2 refresh after create")?;
        self.wire.on_key_advancing_reply();
        (self.chars, self.content_ids, self.create_content_id) = roster(slots);
        tracing::info!(
            new_name = %spec.name,
            total = self.chars.len(),
            "lobby handle: char list refreshed after create"
        );
        Ok(self)
    }

    /// Checks the name, registers the character and refreshes the roster.
    /// A server refusal of the name hands this handle back, so the caller
    /// can submit another name on the same lobby session.
    pub async fn create_character(
        self,
        auth: &AuthSession,
        spec: &CharCreateSpec,
    ) -> Result<CharCreateOutcome> {
        Ok(match self.check_name(spec).await? {
            NameCheckOutcome::Refused { handle, refusal } => {
                CharCreateOutcome::NameRefused { handle, refusal }
            }
            NameCheckOutcome::Passed(handle) => {
                CharCreateOutcome::Created(handle.register_character(auth, spec).await?)
            }
        })
    }

    /// Sends the 0x28 rename of a rename-required character and refreshes the
    /// roster.
    pub async fn rename_character(
        mut self,
        auth: &AuthSession,
        char_id: u32,
        new_name: &str,
    ) -> Result<RenameOutcome> {
        let request = build_view_rename(char_id, 0, new_name, &mut self.wire);
        self.view.write_all(&request).await?;
        self.view.flush().await?;
        tracing::debug!(char_id, new_name, "lobby handle: 0x28 rename sent");
        if let Err(err) = read_create_reply(&mut self.view, "rename character").await {
            let Some(refusal) = LobbyRefusal::of(&err) else {
                return Err(err.context("0x28 rename response"));
            };
            tracing::info!(
                code = refusal.code,
                new_name,
                "lobby handle: rename refused"
            );
            // LSB steps its key counter on an error reply to 0x28
            // (view_session.cpp stepsKeyOnError).
            self.wire.on_key_advancing_reply();
            return Ok(RenameOutcome::Refused {
                handle: self,
                refusal,
            });
        }
        self.wire.on_key_advancing_reply();

        let req_a1 = build_data_a1(auth.account_id, 0, &self.wire.data_identifier());
        self.data.write_all(&req_a1).await?;
        self.data.flush().await?;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, caps) = read_data_charlist(&mut self.data)
            .await
            .context("reading 0xA1 char-list refresh after rename")?;
        self.server_caps = caps;
        let slots = parse_view_chr_info2(&mut self.view)
            .await
            .context("reading chr_info2 refresh after rename")?;
        self.wire.on_key_advancing_reply();
        (self.chars, self.content_ids, self.create_content_id) = roster(slots);
        tracing::info!(char_id, new_name, "lobby handle: character renamed");
        Ok(RenameOutcome::Renamed(self))
    }

    pub async fn delete_character(mut self, auth: &AuthSession, char_id: u32) -> Result<Self> {
        let world_char_id = self
            .chars
            .iter()
            .find(|slot| slot.char_id == char_id)
            .map_or(0, |slot| u32::from(slot.world_char_id));
        let pkt = build_delete_char(char_id, world_char_id, &mut self.wire);
        self.view.write_all(&pkt).await?;
        self.view.flush().await?;
        tracing::debug!(char_id, "lobby handle: 0x14 delete-char sent");

        let mut ack = [0u8; 0x20];
        self.view
            .read_exact(&mut ack)
            .await
            .context("reading 0x14 delete-char ack on view socket")?;
        self.wire.on_key_advancing_reply();

        let req_a1 = build_data_a1(auth.account_id, 0, &self.wire.data_identifier());
        self.data.write_all(&req_a1).await?;
        self.data.flush().await?;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, caps) = read_data_charlist(&mut self.data)
            .await
            .context("reading 0xA1 char-list refresh after delete")?;
        self.server_caps = caps;
        let slots = parse_view_chr_info2(&mut self.view)
            .await
            .context("reading chr_info2 refresh after delete")?;
        self.wire.on_key_advancing_reply();
        (self.chars, self.content_ids, self.create_content_id) = roster(slots);
        tracing::info!(
            char_id,
            total = self.chars.len(),
            "lobby handle: char list refreshed after delete"
        );
        Ok(self)
    }

    pub async fn select(
        mut self,
        char_id: u32,
        char_name: &str,
        key3: [u8; 20],
    ) -> Result<MapHandoff> {
        let req_select = build_view_select(char_id, char_name, &mut self.wire);
        self.send_view_select(char_id, req_select, key3).await
    }

    /// Select by id alone. The 0x07's name is resolved from this handle's own
    /// chr_info2 slots, so no caller can put a name on the wire that LSB will
    /// reject (see [`build_view_select_by_id`]).
    pub async fn select_by_id(mut self, char_id: u32, key3: [u8; 20]) -> Result<MapHandoff> {
        let req_select = build_view_select_by_id(&self.chars, char_id, &mut self.wire)?;
        self.send_view_select(char_id, req_select, key3).await
    }

    async fn send_view_select(
        mut self,
        char_id: u32,
        req_select: Vec<u8>,
        key3: [u8; 20],
    ) -> Result<MapHandoff> {
        self.view.write_all(&req_select).await?;
        self.view.flush().await?;
        tracing::info!(char_id, "lobby: 0x07 select sent");

        let ack =
            read_data_message(&mut self.data, &mut self.view, "0x02 ack (data)", "select").await?;
        if ack[0] != DATA_RESP_SELECT_ACK {
            bail!("expected 0x02 ack after view select, got {ack:?}");
        }
        tracing::info!("lobby: 0x02 ack received");

        let key3 = self.wire.map_key_seed(key3);
        let req_a2 = build_data_a2(&key3);
        self.data.write_all(&req_a2).await?;
        self.data.flush().await?;
        tracing::info!("lobby: 0xA2 handoff sent");

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let mut handoff = lobby_io(
            "lpkt_next_login (view)",
            read_lpkt_next_login(&mut self.view, char_id, &key3),
        )
        .await?;
        if let Some(slot) = self.chars.iter().find(|slot| slot.char_id == char_id) {
            handoff.world_name.clone_from(&slot.world_name);
        }
        handoff.login = self.login;
        tracing::info!(
            server_port = handoff.server_port,
            "lobby: lpkt_next_login received"
        );
        if let Some(account) = self.keep_for.take() {
            self.kept.put(account, self.auth, self.data);
        }
        Ok(handoff)
    }
}

/// Build the 0x07 view-select for `char_id`, taking the name from the account's
/// own chr_info2 slots. LSB looks the selection up with
/// `WHERE charid = ? AND charname = ?` and closes the socket on a mismatch
/// (vendor/server/src/login/view_session.cpp view_session::read_func), so an id the account does
/// not own fails here rather than on the wire — there is no caller-supplied
/// name to fall back to.
fn build_view_select_by_id(
    chars: &[CharSlot],
    char_id: u32,
    wire: &mut LobbyWire,
) -> Result<Vec<u8>> {
    let Some(slot) = chars.iter().find(|c| c.char_id == char_id) else {
        bail!(
            "char id {char_id} not present on account (have: {:?})",
            chars
                .iter()
                .map(|c| (c.char_id, c.name.as_str()))
                .collect::<Vec<_>>()
        );
    };
    Ok(build_view_select(char_id, &slot.name, wire))
}

impl LobbyClient {
    pub fn new(host: impl Into<String>, data_port: u16, view_port: u16) -> Self {
        Self {
            host: host.into(),
            data_port,
            view_port,
            version_code: None,
            excode_client: None,
            file_sum: None,
            kept: KeptSlot::default(),
            step: watch::Sender::new(SignInStep::default()),
        }
    }

    /// The step the running sign-in waits on, for a progress line.
    pub fn sign_in_steps(&self) -> watch::Receiver<SignInStep> {
        self.step.subscribe()
    }

    /// Puts the step back to the first before a new sign-in.
    pub fn restart_sign_in_steps(&self) {
        self.step.send_replace(SignInStep::default());
    }

    pub fn with_version_code(mut self, version_code: Option<String>) -> Self {
        self.version_code = version_code;
        self
    }

    pub fn with_excode_client(mut self, excode_client: Option<u16>) -> Self {
        self.excode_client = excode_client;
        self
    }

    pub fn with_file_sum(mut self, file_sum: Option<u32>) -> Self {
        self.file_sum = file_sum;
        self
    }

    pub async fn open(&self, auth: &AuthSession) -> Result<LobbyHandle> {
        let view = self.connect(self.view_port).await?;
        tracing::info!("lobby: view socket connected");
        let data = self.connect(self.data_port).await?;
        tracing::info!("lobby: data socket connected");
        self.log_in(auth, view, data, DataConnection::New).await
    }

    async fn log_in(
        &self,
        auth: &AuthSession,
        mut view: TcpStream,
        mut data: TcpStream,
        connection: DataConnection,
    ) -> Result<LobbyHandle> {
        let version_code = self
            .version_code
            .clone()
            .unwrap_or_else(client_version_code);
        let excode_client = self.excode_client.unwrap_or_else(client_excode_client);
        let file_sum = self.file_sum.or_else(client_file_sum);
        let mut wire = LobbyWire::for_session(auth, file_sum)?;
        if connection == DataConnection::New {
            data.write_all(&build_data_hello(&wire.data_identifier()))
                .await?;
            data.flush().await?;
        }
        let login = build_lobby_login(&wire, &version_code, excode_client);
        view.write_all(&login).await?;
        view.flush().await?;
        tracing::info!(
            version_code,
            excode_client = format_args!("{excode_client:#06x}"),
            auth_code = ?auth.auth_code,
            playonline = wire.is_playonline(),
            "lobby: 0x26 lobby login sent"
        );
        let key = lobby_io("0x05 key (view)", read_key_reply(&mut view)).await?;
        wire.on_login_good(key.key);
        self.step.send_replace(SignInStep::PlayerData);
        tracing::info!(
            key = format_args!("{:#010x}", key.key),
            expansions = ?key.expansion_names(),
            features = ?key.feature_names(),
            "lobby: 0x05 key received"
        );

        request_player_data(&mut view, &mut data, &mut wire, connection).await?;

        let req_a1 = build_data_a1(auth.account_id, 0, &wire.data_identifier());
        data.write_all(&req_a1).await?;
        data.flush().await?;
        tracing::info!(
            account_id = auth.account_id,
            "lobby: 0xA1 char-list request sent"
        );

        let (charlist, server_caps) =
            lobby_io("0xA1 char-list (data)", read_data_charlist(&mut data)).await?;
        tracing::info!(
            count = charlist.characters.len(),
            "lobby: 0xA1 char-list received"
        );
        let slots = lobby_io("chr_info2 (view)", parse_view_chr_info2(&mut view)).await?;
        wire.on_key_advancing_reply();

        let (chars, content_ids, create_content_id) = roster(slots);
        tracing::info!(
            populated = chars.len(),
            content_ids,
            "lobby: chr_info2 parsed"
        );

        // A sign-in asks for the worlds before it shows the list; creation asks
        // again.
        self.step.send_replace(SignInStep::ServerData);
        request_world_list(&mut view, &mut wire).await?;

        Ok(LobbyHandle {
            view,
            data,
            chars,
            content_ids,
            create_content_id,
            wire,
            server_caps,
            login: LoginMasks {
                server: key,
                installed: u32::from(excode_client),
            },
            auth: auth.clone(),
            kept: self.kept.clone(),
            keep_for: None,
        })
    }

    pub async fn handshake(
        &self,
        auth: &AuthSession,
        char_id: u32,
        _search_server_ip: u32,
        key3: [u8; 20],
    ) -> Result<MapHandoff> {
        let handle = self.open(auth).await?;
        if handle.chars.is_empty() {
            bail!("no characters found for account");
        }
        handle.select_by_id(char_id, key3).await
    }

    pub async fn handshake_by_name(
        &self,
        auth: &AuthSession,
        char_name: &str,
        key3: [u8; 20],
    ) -> Result<(u32, MapHandoff)> {
        let handle = self.open(auth).await?;
        if handle.chars.is_empty() {
            bail!("no characters found for account");
        }
        let slot = handle
            .chars()
            .iter()
            .find(|c| c.name == char_name)
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "no character named '{char_name}' on account (have: {:?})",
                    handle
                        .chars()
                        .iter()
                        .map(|c| c.name.as_str())
                        .collect::<Vec<_>>()
                )
            })?;
        let handoff = handle.select(slot.char_id, &slot.name, key3).await?;
        Ok((slot.char_id, handoff))
    }

    pub async fn create_character(&self, auth: &AuthSession, spec: &CharCreateSpec) -> Result<()> {
        let LobbyHandle {
            mut view,
            mut wire,
            create_content_id,
            server_caps,
            ..
        } = self.open(auth).await?;
        tracing::debug!("create_character: lobby open complete");
        // The flag shares the 0x21 world number's low byte, so only a server that advertises it
        // gets it.
        let skip_intro_cs = spec.skip_intro_cs & u8::from(server_caps & CAP_SKIP_INTRO_CS != 0);

        let name_check = build_view_name_check(create_content_id, spec, &mut wire);
        view.write_all(&name_check).await?;
        view.flush().await?;
        tracing::debug!(name = %spec.name, "create_character: 0x22 name check sent");
        read_create_reply(&mut view, "name check")
            .await
            .context("0x22 name check response")?;
        wire.on_key_advancing_reply();

        let register_char =
            build_view_register_char(create_content_id, spec, skip_intro_cs, &mut wire);
        view.write_all(&register_char).await?;
        view.flush().await?;
        tracing::debug!(
            race = spec.race,
            job = spec.job,
            nation = spec.nation,
            size = spec.size,
            face = spec.face,
            skip_intro_cs = skip_intro_cs != 0,
            "create_character: 0x21 register sent"
        );
        read_create_reply(&mut view, "register character")
            .await
            .context("0x21 register character response")?;

        Ok(())
    }

    async fn connect(&self, port: u16) -> Result<TcpStream> {
        lobby_io("TCP connect", async {
            TcpStream::connect((self.host.as_str(), port))
                .await
                .with_context(|| format!("TCP connect to {}:{}", self.host, port))
        })
        .await
    }
}

fn build_data_hello(session_hash: &[u8; 16]) -> Vec<u8> {
    let mut buf = vec![0u8; IXFF_HEADER_SIZE];
    buf[0] = DATA_CMD_HELLO;
    buf[12..28].copy_from_slice(session_hash);
    buf
}

fn build_data_a1(account_id: u32, search_server_ip: u32, session_hash: &[u8; 16]) -> Vec<u8> {
    let mut buf = vec![0u8; 28];
    buf[0] = DATA_CMD_CHAR_LIST;
    buf[1..5].copy_from_slice(&account_id.to_le_bytes());
    buf[5..9].copy_from_slice(&search_server_ip.to_le_bytes());
    buf[12..28].copy_from_slice(session_hash);
    buf
}

fn build_lobby_login(wire: &LobbyWire, version_code: &str, excode_client: u16) -> Vec<u8> {
    let mut buf = vec![0u8; LOBBY_LOGIN_PACKET_SIZE];
    buf[0..4].copy_from_slice(&(LOBBY_LOGIN_PACKET_SIZE as u32).to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_LOBBY_LOGIN.to_le_bytes());
    buf[LOBBY_LOGIN_CLIENT_CODE_OFFSET] = LOBBY_LOGIN_CLIENT_CODE_ENGLISH;
    buf[LOBBY_LOGIN_AUTH_CODE_OFFSET..LOBBY_LOGIN_AUTH_CODE_OFFSET + LOBBY_AUTH_CODE_LEN]
        .copy_from_slice(&wire.auth_code().0);
    let version = version_code.as_bytes();
    let n = version.len().min(LOBBY_LOGIN_VERSION_LEN - 1);
    buf[LOBBY_LOGIN_VERSION_OFFSET..LOBBY_LOGIN_VERSION_OFFSET + n].copy_from_slice(&version[..n]);
    buf[LOBBY_LOGIN_EXCODE_OFFSET..LOBBY_LOGIN_EXCODE_OFFSET + 4]
        .copy_from_slice(&u32::from(excode_client).to_le_bytes());
    wire.seal(&mut buf);
    buf
}

fn parse_key_reply(buf: &[u8; KEY_PACKET_SIZE]) -> Result<LobbyKey> {
    let term = u32::from_le_bytes(buf[4..8].try_into().unwrap());
    if term != IXFF_TERMINATOR {
        bail!("0x05 key: bad terminator {term:#x}");
    }
    let cmd = u32::from_le_bytes(buf[8..12].try_into().unwrap());
    if cmd != VIEW_RESP_KEY {
        bail!("0x05 key: unexpected command {cmd:#x}");
    }
    let word = |at: usize| u32::from_le_bytes(buf[at..at + 4].try_into().unwrap());
    Ok(LobbyKey {
        key: word(KEY_OFFSET),
        excode_server: word(KEY_EXCODE_SERVER_OFFSET),
        excode_server2: word(KEY_EXCODE_SERVER2_OFFSET),
    })
}

/// The 0x26 is answered with the 0x28-byte key on success or LSB's 0x24-byte
/// error frame when the server refuses the login. A refusal that is not
/// [`LobbyRefusal::is_transient`] is a verdict, so
/// [`crate::auth_client::is_auth_rejected`] reports it and nothing retries it.
async fn read_key_reply(stream: &mut TcpStream) -> Result<LobbyKey> {
    let mut size_bytes = [0u8; 4];
    stream
        .read_exact(&mut size_bytes)
        .await
        .context("reading 0x05 key reply size (server may have closed socket)")?;
    let size = u32::from_le_bytes(size_bytes) as usize;
    match size {
        KEY_PACKET_SIZE => {
            let mut buf = [0u8; KEY_PACKET_SIZE];
            buf[0..4].copy_from_slice(&size_bytes);
            stream
                .read_exact(&mut buf[4..])
                .await
                .context("reading 0x05 key reply body")?;
            parse_key_reply(&buf)
        }
        VIEW_REPLY_ERROR_SIZE => {
            let mut rest = vec![0u8; size - 4];
            stream
                .read_exact(&mut rest)
                .await
                .context("reading 0x26 error reply body")?;
            let refusal = decode_view_error(&rest, "0x26")?;
            tracing::warn!(code = refusal.code, "lobby: lobby login refused");
            Err(refusal.into())
        }
        other => bail!("0x26 reply: implausible size {other:#x} (want 0x28 or 0x24)"),
    }
}

fn build_data_a2(key3: &[u8; 20]) -> Vec<u8> {
    let mut buf = vec![0u8; 28];
    buf[0] = DATA_CMD_HANDOFF;
    buf[1..21].copy_from_slice(key3);
    buf
}

/// vendor/server/src/login/view_session.cpp view_session::read_func requestedCharacterID reads the selected char id at
/// buffer offset 28 and copies `PacketNameLength - 1` name bytes from offset 36
/// (`PacketNameLength = 16`, vendor/server/src/common/utils.h).
const VIEW_SELECT_CHAR_ID_OFFSET: usize = 28;
const VIEW_SELECT_WORLD_CHAR_ID_OFFSET: usize = 32;
const VIEW_SELECT_NAME_OFFSET: usize = 36;
const VIEW_SELECT_NAME_LEN: usize = 15;
// vendor/server/src/login/data_session.cpp data_session::read_func ffxi_id_world
const WORLD_CHAR_ID_MASK: u32 = 0xFFFF;
// research/XiPackets/lobby/C2S_0x0007_RequestSelectChr.md: the 0x07 goes on
// past the name with passwd, the DLL hash index and the authcode checksum.
const VIEW_SELECT_PACKET_SIZE: u32 = 0x58;
const VIEW_SELECT_PASSWD_OFFSET: usize = 0x34;
const VIEW_SELECT_DLL_HASH_OFFSET: usize = 0x44;
const VIEW_SELECT_CHECKSUM_OFFSET: usize = 0x48;
const PASSWD_LEN: usize = 16;

fn build_view_select(char_id: u32, char_name: &str, wire: &mut LobbyWire) -> Vec<u8> {
    let passwd = wire.next_passwd();
    let mut buf = vec![0u8; VIEW_SELECT_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&VIEW_SELECT_PACKET_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_SELECT.to_le_bytes());
    buf[VIEW_SELECT_CHAR_ID_OFFSET..VIEW_SELECT_CHAR_ID_OFFSET + 4]
        .copy_from_slice(&char_id.to_le_bytes());

    buf[VIEW_SELECT_WORLD_CHAR_ID_OFFSET..VIEW_SELECT_WORLD_CHAR_ID_OFFSET + 4]
        .copy_from_slice(&(char_id & WORLD_CHAR_ID_MASK).to_le_bytes());
    let name_bytes = char_name.as_bytes();
    let n = name_bytes.len().min(VIEW_SELECT_NAME_LEN);
    buf[VIEW_SELECT_NAME_OFFSET..VIEW_SELECT_NAME_OFFSET + n].copy_from_slice(&name_bytes[..n]);
    buf[VIEW_SELECT_PASSWD_OFFSET..VIEW_SELECT_PASSWD_OFFSET + PASSWD_LEN].copy_from_slice(&passwd);
    buf[VIEW_SELECT_DLL_HASH_OFFSET..VIEW_SELECT_DLL_HASH_OFFSET + 4]
        .copy_from_slice(&SELECT_DLL_HASH_INDEX.to_le_bytes());
    buf[VIEW_SELECT_CHECKSUM_OFFSET..VIEW_SELECT_CHECKSUM_OFFSET + PASSWD_LEN]
        .copy_from_slice(&wire.select_checksum(&passwd, char_id));
    wire.seal(&mut buf);
    buf
}

// The observed layout is in docs/lobby-login-bytes.md, "0x14 (0x34 bytes)".
const DELETE_CHAR_PACKET_SIZE: u32 = 0x34;
const DELETE_CHAR_PASSWD_OFFSET: usize = 0x24;

pub fn build_delete_char(content_id: u32, world_id: u32, wire: &mut LobbyWire) -> Vec<u8> {
    let mut buf = vec![0u8; DELETE_CHAR_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&DELETE_CHAR_PACKET_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_DELETE_CHAR.to_le_bytes());
    buf[28..32].copy_from_slice(&content_id.to_le_bytes());
    buf[32..36].copy_from_slice(&world_id.to_le_bytes());
    buf[DELETE_CHAR_PASSWD_OFFSET..DELETE_CHAR_PASSWD_OFFSET + PASSWD_LEN]
        .copy_from_slice(&wire.next_passwd());
    wire.seal(&mut buf);
    buf
}

// research/XiPackets/lobby/C2S_0x0028_RequestRenameChr.md
const RENAME_PACKET_SIZE: u32 = 0x44;
const RENAME_CONTENT_ID_OFFSET: usize = 0x1C;
const RENAME_WORLD_ID_OFFSET: usize = 0x20;
const RENAME_NAME_OFFSET: usize = 0x24;
const RENAME_PASSWD_OFFSET: usize = 0x34;

fn build_view_rename(content_id: u32, world_id: u32, name: &str, wire: &mut LobbyWire) -> Vec<u8> {
    let mut buf = vec![0u8; RENAME_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&RENAME_PACKET_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_RENAME.to_le_bytes());
    buf[RENAME_CONTENT_ID_OFFSET..RENAME_CONTENT_ID_OFFSET + 4]
        .copy_from_slice(&content_id.to_le_bytes());
    buf[RENAME_WORLD_ID_OFFSET..RENAME_WORLD_ID_OFFSET + 4]
        .copy_from_slice(&world_id.to_le_bytes());
    let n = name.len().min(NAME_CHECK_TEXT_MAX);
    buf[RENAME_NAME_OFFSET..RENAME_NAME_OFFSET + n].copy_from_slice(&name.as_bytes()[..n]);
    if let Some(passwd) = wire.next_playonline_passwd() {
        buf[RENAME_PASSWD_OFFSET..RENAME_PASSWD_OFFSET + PASSWD_LEN].copy_from_slice(&passwd);
    }
    wire.seal(&mut buf);
    buf
}

#[derive(Debug, Clone)]
pub struct CharCreateSpec {
    pub name: String,

    pub race: u8,

    pub job: u8,

    pub nation: u8,

    pub size: u8,

    pub face: u8,

    /// The world to create on, as the 0x23 world list names it. Empty leaves
    /// the choice to the server.
    pub world_name: String,

    /// The Gold World Pass typed at creation; empty for none.
    pub gold_world_pass: String,

    /// 1 = skip the opening (new-character) cutscene. A Kuluu port addition: it
    /// rides the low byte of the 0x21 block's world number, which the reference
    /// sends as 0, so it is sent only to a server that advertises the flag.
    pub skip_intro_cs: u8,
}

// The observed layout is in docs/lobby-login-bytes.md, "0x22 (0x60 bytes)".
// LSB reads the name at +0x20 and the pass at +0x50
// (vendor/server/src/login/view_session.cpp, case 0x22).
const NAME_CHECK_PACKET_SIZE: u32 = 0x60;
const NAME_CHECK_CONTENT_ID_OFFSET: usize = 0x1C;
const NAME_CHECK_NAME_OFFSET: usize = 0x20;
const NAME_CHECK_PASSWD_OFFSET: usize = 0x30;
const NAME_CHECK_WORLD_NAME_OFFSET: usize = 0x40;
const NAME_CHECK_WORLD_PASS_OFFSET: usize = 0x50;
/// Each text field is 16 bytes and keeps a terminating zero.
const NAME_CHECK_TEXT_MAX: usize = 15;
const NAME_CHECK_WORLD_PASS_MAX: usize = 10;
/// The pass field's bytes after its terminator, except the last.
const NAME_CHECK_WORLD_PASS_FILL: u8 = 0xFF;

fn build_view_name_check(content_id: u32, spec: &CharCreateSpec, wire: &mut LobbyWire) -> Vec<u8> {
    let mut buf = vec![0u8; NAME_CHECK_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&NAME_CHECK_PACKET_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_NAME_CHECK.to_le_bytes());
    buf[NAME_CHECK_CONTENT_ID_OFFSET..NAME_CHECK_CONTENT_ID_OFFSET + 4]
        .copy_from_slice(&content_id.to_le_bytes());
    for (offset, text) in [
        (NAME_CHECK_NAME_OFFSET, &spec.name),
        (NAME_CHECK_WORLD_NAME_OFFSET, &spec.world_name),
    ] {
        let n = text.len().min(NAME_CHECK_TEXT_MAX);
        buf[offset..offset + n].copy_from_slice(&text.as_bytes()[..n]);
    }
    let pass = spec.gold_world_pass.as_bytes();
    let n = pass.len().min(NAME_CHECK_WORLD_PASS_MAX);
    let field = &mut buf[NAME_CHECK_WORLD_PASS_OFFSET..NAME_CHECK_PACKET_SIZE as usize];
    field.fill(NAME_CHECK_WORLD_PASS_FILL);
    field[..n].copy_from_slice(&pass[..n]);
    field[n] = 0;
    field[field.len() - 1] = 0;
    buf[NAME_CHECK_PASSWD_OFFSET..NAME_CHECK_PASSWD_OFFSET + PASSWD_LEN]
        .copy_from_slice(&wire.next_passwd());
    wire.seal(&mut buf);
    buf
}

/// A request that carries only the passwd: 0x1F and 0x24.
fn build_view_passwd_request(command: u32, wire: &mut LobbyWire) -> Vec<u8> {
    let mut buf = vec![0u8; WORLD_LIST_REQUEST_SIZE as usize];
    buf[0..4].copy_from_slice(&WORLD_LIST_REQUEST_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&command.to_le_bytes());
    buf[WORLD_LIST_PASSWD_OFFSET..WORLD_LIST_PASSWD_OFFSET + PASSWD_LEN]
        .copy_from_slice(&wire.next_passwd());
    wire.seal(&mut buf);
    buf
}

/// Sends the 0x1F, which has the server ask for the 0xA1 on the data
/// connection, and waits for that 0x01.
async fn request_player_data(
    view: &mut TcpStream,
    data: &mut TcpStream,
    wire: &mut LobbyWire,
    connection: DataConnection,
) -> Result<()> {
    let mut retries = match connection {
        DataConnection::New => HELLO_RETRIES,
        DataConnection::Kept => 0,
    };
    loop {
        let request = build_view_passwd_request(VIEW_CMD_PLAYER_DATA, wire);
        view.write_all(&request).await?;
        view.flush().await?;
        tracing::info!("lobby: 0x1F player data request sent");
        let reply = read_data_message(data, view, "0x01 request (data)", "0x1F");
        // A kept connection is read again only once it is asked
        // (vendor/server/src/login/data_session.cpp data_session::read_func).
        let reply = match connection {
            DataConnection::New => reply.await,
            DataConnection::Kept => tokio::time::timeout(KEPT_REPLY_TIMEOUT, reply)
                .await
                .context("the kept data connection did not answer the 0x1F")?,
        };
        match reply {
            Ok(message) if message[0] == DATA_REQ_CHAR_LIST => return Ok(()),
            Ok(message) => bail!("expected 0x01 after 0x1F, got {message:?}"),
            Err(err) if retries > 0 && hello_not_read_yet(&err) => {
                retries -= 1;
                tracing::info!("lobby: 0x1F refused before the server read the 0xFE; asking again");
                tokio::time::sleep(HELLO_RETRY_WAIT).await;
            }
            Err(err) => return Err(err),
        }
    }
}

/// Whether the 0x1F was refused because the server knows no data connection
/// for the session.
fn hello_not_read_yet(err: &anyhow::Error) -> bool {
    LobbyRefusal::of(err)
        .is_some_and(|refusal| refusal.code == lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER)
}

/// Asks for the worlds with the 0x24 and reads the 0x23 that answers it.
async fn request_world_list(view: &mut TcpStream, wire: &mut LobbyWire) -> Result<Vec<LobbyWorld>> {
    let request = build_view_passwd_request(VIEW_CMD_WORLD_LIST, wire);
    view.write_all(&request).await?;
    view.flush().await?;
    tracing::debug!("lobby: 0x24 world list request sent");
    let reply = lobby_io("0x23 world list", read_world_list(view)).await;
    // LSB steps its key counter on the reply and on a refusal of 0x24.
    if reply
        .as_ref()
        .map_or_else(|err| LobbyRefusal::of(err).is_some(), |_| true)
    {
        wire.on_key_advancing_reply();
    }
    reply.context("0x24 world list")
}

/// Reads the 0x23 world list, or the refusal that answers 0x24.
async fn read_world_list(stream: &mut TcpStream) -> Result<Vec<LobbyWorld>> {
    let mut size_bytes = [0u8; 4];
    stream
        .read_exact(&mut size_bytes)
        .await
        .context("reading the world list size")?;
    let size = u32::from_le_bytes(size_bytes) as usize;
    if !(WORLD_ENTRIES_OFFSET..=64 * 1024).contains(&size) {
        bail!("implausible world list size {size:#x}");
    }
    let mut packet = vec![0u8; size];
    packet[..4].copy_from_slice(&size_bytes);
    stream
        .read_exact(&mut packet[4..])
        .await
        .context("reading the world list body")?;
    if size == VIEW_REPLY_ERROR_SIZE && packet[8] == VIEW_REPLY_ERROR_RESULT {
        return Err(anyhow::Error::new(decode_view_error(
            &packet[4..],
            "world list",
        )?));
    }
    parse_world_list(&packet)
}

fn parse_world_list(packet: &[u8]) -> Result<Vec<LobbyWorld>> {
    let word = |at: usize| u32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
    if packet.len() < WORLD_ENTRIES_OFFSET
        || word(4) != IXFF_TERMINATOR
        || word(8) != VIEW_RESP_WORLD_LIST
    {
        bail!("not a world list reply");
    }
    let count = word(WORLD_COUNT_OFFSET) as usize;
    if count > (packet.len() - WORLD_ENTRIES_OFFSET) / WORLD_ENTRY_SIZE {
        bail!("world list of {count} does not fit {} bytes", packet.len());
    }
    Ok((0..count)
        .map(|i| {
            let at = WORLD_ENTRIES_OFFSET + i * WORLD_ENTRY_SIZE;
            let name = &packet[at + 4..at + 4 + WORLD_NAME_LEN];
            let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            LobbyWorld {
                id: word(at),
                name: String::from_utf8_lossy(&name[..end]).into_owned(),
            }
        })
        .collect())
}

// The observed layout is in docs/lobby-login-bytes.md, "0x21 (0x90 bytes)". The
// creation block's field names follow LSB's `TC_OPERATION_MAKE`.
const REGISTER_CHAR_PACKET_SIZE: u32 = 0x90;
const REGISTER_CHAR_CONTENT_ID_OFFSET: usize = 0x1C;
const REGISTER_CHAR_PASSWD_OFFSET: usize = 0x20;
const REGISTER_RACE_OFFSET: usize = 0x30;
const REGISTER_MAIN_JOB_OFFSET: usize = 0x32;
const REGISTER_FACE_TYPE_OFFSET: usize = 0x34;
const REGISTER_NATION_OFFSET: usize = 0x36;
const REGISTER_HAIR_OFFSET: usize = 0x38;
const REGISTER_SIZE_OFFSET: usize = 0x39;
/// The world number, which the reference sends as 0. Its low byte carries
/// [`CharCreateSpec::skip_intro_cs`].
const REGISTER_WORLD_OFFSET: usize = 0x3A;
/// Eight u16 look words: face and race, then head to sub.
const REGISTER_LOOK_OFFSET: usize = 0x3C;
const REGISTER_LEVEL_OFFSET: usize = 0x4D;
/// The observed look words after the first, for head, body, hands, legs, feet, main and sub.
const REGISTER_STARTING_LOOK: [u16; 7] = [0x1000, 0x2008, 0x3008, 0x4008, 0x5008, 0x6000, 0x7000];
const REGISTER_STARTING_LEVEL: u8 = 1;

/// `spec.face` packs the face and the hair: `face_type * 2 + hair`.
fn build_view_register_char(
    content_id: u32,
    spec: &CharCreateSpec,
    skip_intro_cs: u8,
    wire: &mut LobbyWire,
) -> Vec<u8> {
    let mut buf = vec![0u8; REGISTER_CHAR_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&REGISTER_CHAR_PACKET_SIZE.to_le_bytes());
    buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    buf[8..12].copy_from_slice(&VIEW_CMD_REGISTER_CHAR.to_le_bytes());
    let mut put = |offset: usize, bytes: &[u8]| {
        buf[offset..offset + bytes.len()].copy_from_slice(bytes);
    };
    put(REGISTER_CHAR_CONTENT_ID_OFFSET, &content_id.to_le_bytes());
    put(REGISTER_CHAR_PASSWD_OFFSET, &wire.next_passwd());
    put(REGISTER_RACE_OFFSET, &u16::from(spec.race).to_le_bytes());
    put(REGISTER_MAIN_JOB_OFFSET, &[spec.job]);
    put(
        REGISTER_FACE_TYPE_OFFSET,
        &u16::from(spec.face / 2).to_le_bytes(),
    );
    put(REGISTER_NATION_OFFSET, &[spec.nation]);
    put(REGISTER_HAIR_OFFSET, &[spec.face % 2]);
    put(REGISTER_SIZE_OFFSET, &[spec.size]);
    put(REGISTER_WORLD_OFFSET, &[skip_intro_cs]);
    let first_look = (u16::from(spec.race) << 8) | u16::from(spec.face);
    for (i, word) in std::iter::once(first_look)
        .chain(REGISTER_STARTING_LOOK)
        .enumerate()
    {
        put(REGISTER_LOOK_OFFSET + i * 2, &word.to_le_bytes());
    }
    put(REGISTER_LEVEL_OFFSET, &[REGISTER_STARTING_LEVEL]);
    wire.seal(&mut buf);
    buf
}

// vendor/server/src/login/view_session.cpp view_session::read_func: the ixff
// result reply on success, loginHelpers::generateErrorMessage otherwise.
const VIEW_REPLY_RESULT_SIZE: usize = 0x20;
const VIEW_REPLY_ERROR_SIZE: usize = 0x24;
const VIEW_REPLY_ERROR_RESULT: u8 = 0x04;

/// The server refused a view-socket request with this loginErrors code.
/// The reference shows the refusal as FFXI-3000 plus the code: a duplicate
/// login, code 201, reads FFXI-3201
/// (docs/lobby-session-paired-observations-20261128.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("server refused with loginErrors code {code} ({name})", name = lobby_error::name(*.code).unwrap_or("unknown"))]
pub struct LobbyRefusal {
    pub code: u16,
}

impl LobbyRefusal {
    /// The refusal anywhere in `err`'s cause chain.
    pub fn of(err: &anyhow::Error) -> Option<Self> {
        err.chain()
            .find_map(|cause| cause.downcast_ref::<Self>().copied())
    }

    /// The number the reference prints after "FFXI-".
    pub fn ffxi_error_number(self) -> u32 {
        3000 + u32::from(self.code)
    }

    /// Whether a later attempt with the same inputs can succeed: a duplicate
    /// login, a full world or an unreachable server. Every other code is the
    /// server's verdict on the account or character.
    pub fn is_transient(self) -> bool {
        matches!(
            self.code,
            lobby_error::CHARACTER_ALREADY_LOGGED_IN
                | lobby_error::WORLD_IS_FULL
                | lobby_error::UNABLE_TO_CONNECT_TO_WORLD_SERVER
                | lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER
        )
    }

    /// A duplicate login: the server still holds the earlier session.
    pub fn is_already_logged_in(self) -> bool {
        self.code == lobby_error::CHARACTER_ALREADY_LOGGED_IN
    }
}

/// Reads the data-port message that answers a view request. A refusal arrives
/// on the view socket and the data port then says nothing, so both are watched.
async fn read_data_message(
    data: &mut TcpStream,
    view: &mut TcpStream,
    step: &'static str,
    stage: &str,
) -> Result<[u8; DATA_SERVER_MESSAGE_SIZE]> {
    let mut message = [0u8; DATA_SERVER_MESSAGE_SIZE];
    let mut view_prefix: Option<([u8; 4], usize)> = None;
    lobby_io(step, async {
        let data_read = data.read_exact(&mut message);
        tokio::pin!(data_read);
        loop {
            tokio::select! {
                read = &mut data_read => {
                    read.with_context(|| format!("reading {step} on data port"))?;
                    return Ok(());
                }
                ready = view.readable() => {
                    ready?;
                    // Readiness can be stale; only bytes count as a reply.
                    let mut probe = [0u8; 4];
                    match view.try_read(&mut probe) {
                        Ok(n) => {
                            view_prefix = Some((probe, n));
                            return Ok(());
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(err) => return Err(err.into()),
                    }
                }
            }
        }
    })
    .await?;
    if let Some((prefix, n)) = view_prefix {
        return Err(read_view_refusal(view, prefix, n, stage).await);
    }
    Ok(message)
}

/// The error a view reply that arrived instead of the data-port ack becomes:
/// the server's refusal when it is an error frame, else a protocol error.
async fn read_view_refusal(
    stream: &mut TcpStream,
    mut size_bytes: [u8; 4],
    have: usize,
    stage: &str,
) -> anyhow::Error {
    if have == 0 {
        // A closed socket is a transport drop, so it carries an I/O error.
        return anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))
            .context(format!("{stage}: the lobby closed the view socket"));
    }
    let rest_of_size = lobby_io("view reply", async {
        stream.read_exact(&mut size_bytes[have..]).await?;
        Ok(())
    })
    .await;
    if let Err(err) = rest_of_size {
        return err.context(format!("{stage}: reading the view reply"));
    }
    let size = u32::from_le_bytes(size_bytes) as usize;
    if size != VIEW_REPLY_ERROR_SIZE {
        return anyhow::anyhow!(
            "{stage}: unexpected view reply of {size:#x} bytes before the data ack"
        );
    }
    let mut rest = [0u8; VIEW_REPLY_ERROR_SIZE - 4];
    let read = lobby_io("view error reply", async {
        stream.read_exact(&mut rest).await?;
        Ok(())
    })
    .await;
    if let Err(err) = read {
        return err.context(format!("{stage}: reading the error reply"));
    }
    match decode_view_error(&rest, stage) {
        Ok(refusal) => {
            tracing::warn!(code = refusal.code, "lobby: {stage} refused before the ack");
            refusal.into()
        }
        Err(err) => err,
    }
}

/// The number the reference shows for a lobby failure that has no refusal
/// code: FFXI-3113 for a time out and FFXI-3101 for a dropped connection.
pub fn lobby_transport_code(err: &anyhow::Error) -> Option<u16> {
    if err
        .chain()
        .any(|c| c.downcast_ref::<LobbyTimedOut>().is_some())
    {
        return Some(113);
    }
    err.chain()
        .any(|c| c.downcast_ref::<std::io::Error>().is_some())
        .then_some(101)
}

/// Decodes the error reply body that follows its 4-byte size.
fn decode_view_error(rest: &[u8], stage: &str) -> Result<LobbyRefusal> {
    let term = u32::from_le_bytes(rest[0..4].try_into().unwrap());
    if term != IXFF_TERMINATOR {
        bail!("{stage} error reply: bad terminator {term:#x}");
    }
    if rest[4] != VIEW_REPLY_ERROR_RESULT {
        bail!("{stage} error reply: unexpected result {:#x}", rest[4]);
    }
    let at = VIEW_ERROR_CODE_OFFSET - 4;
    let code = u16::from_le_bytes(rest[at..at + 2].try_into().unwrap());
    Ok(LobbyRefusal { code })
}

async fn read_create_reply(stream: &mut TcpStream, stage: &str) -> Result<()> {
    let mut size_bytes = [0u8; 4];
    stream
        .read_exact(&mut size_bytes)
        .await
        .with_context(|| format!("reading {stage} reply size (server may have closed socket)"))?;
    let size = u32::from_le_bytes(size_bytes) as usize;
    if size != VIEW_REPLY_RESULT_SIZE && size != VIEW_REPLY_ERROR_SIZE {
        bail!("{stage}: implausible reply size {size:#x} (want 0x20 or 0x24)");
    }
    let mut rest = vec![0u8; size - 4];
    stream
        .read_exact(&mut rest)
        .await
        .with_context(|| format!("reading {stage} reply body"))?;

    let term = u32::from_le_bytes(rest[0..4].try_into().unwrap());
    if term != IXFF_TERMINATOR {
        bail!("{stage}: bad terminator {term:#x}");
    }
    let result = rest[4];
    match (size, result) {
        (0x20, 0x03) => Ok(()),
        (0x24, 0x04) => {
            Err(anyhow::Error::new(decode_view_error(&rest, stage)?).context(stage.to_owned()))
        }
        _ => bail!("{stage}: unexpected reply size={size:#x} result={result:#x}"),
    }
}

async fn read_data_charlist(stream: &mut TcpStream) -> Result<(CharList, u32)> {
    let mut buf = vec![0u8; DATA_CHARLIST_SIZE];
    stream
        .read_exact(&mut buf)
        .await
        .context("reading 0xA1 char list")?;
    if buf[0] != DATA_RESP_CHAR_LIST {
        bail!("expected 0x03 char-list response code, got {:#x}", buf[0]);
    }
    let count = buf[1] as usize;
    let mut chars = Vec::with_capacity(count);
    for i in 0..count.min(16) {
        let off = 16 * (i + 1);
        let entry = CharListEntry {
            content_id: u32::from_le_bytes(buf[off..off + 4].try_into().unwrap()),
            char_id_main: u16::from_le_bytes(buf[off + 4..off + 6].try_into().unwrap()),
            world_id: buf[off + 6],
            char_id_extra: buf[off + 7],
        };
        chars.push(entry);
    }
    Ok((CharList { characters: chars }, parse_server_caps(&buf)))
}

fn parse_server_caps(buf: &[u8]) -> u32 {
    let key = u32::from_le_bytes(buf[CAP_KEY_OFFSET..CAP_WORD_OFFSET].try_into().unwrap());
    if key == KULUU_CAP_KEY {
        u32::from_le_bytes(
            buf[CAP_WORD_OFFSET..CAP_WORD_OFFSET + 4]
                .try_into()
                .unwrap(),
        )
    } else {
        0
    }
}

/// Offsets into the lpkt_chr_info2 body (the packet past its 4-byte size
/// field): the slot count sits at the end of the ixff header, then one
/// `chr_info2_sub2` record per populated slot.
const CHR_INFO2_COUNT_OFFSET: usize = 24;
const CHR_INFO2_SLOTS_OFFSET: usize = 28;
const CHR_INFO2_SLOT_SIZE: usize = 140;
const CHR_INFO2_SLOT_WORLD_CHAR_ID_OFFSET: usize = 4;
const CHR_INFO2_SLOT_NAME_OFFSET: usize = 12;
/// Roster flag bits (docs/lobby-provider.md "Roster entry").
const CHR_INFO2_SLOT_FLAGS_OFFSET: usize = 10;
const SLOT_FLAG_RENAME: u8 = 0x01;
const SLOT_FLAG_RACE_CHANGE: u8 = 0x02;
const CHR_INFO2_SLOT_NAME_LEN: usize = 16;
/// The world name follows the character name, in a field of the same length.
const CHR_INFO2_SLOT_WORLD_NAME_OFFSET: usize =
    CHR_INFO2_SLOT_NAME_OFFSET + CHR_INFO2_SLOT_NAME_LEN;
// vendor/server/src/login/login_packets.h TC_OPERATION_MAKE (mon_no, face_no,
// GrapIDTbl, zone_no2 field widths).
const CHR_INFO2_RACE_MASK: u16 = 0x00FF;
const CHR_INFO2_FACE_MASK: u16 = 0x00FF;
const GRAP_ID_MODEL_MASK: u16 = 0x0FFF;
const GRAP_ID_SLOT_SHIFT: u32 = 12;
const ZONE_NO2_HIGH_BIT: u8 = 0x01;
/// The TC_OPERATION_MAKE look record inside a slot.
const CHR_INFO2_SLOT_MAKE_OFFSET: usize = 44;
/// Main job id and its level inside the look record. Checked against the
/// account database on the local LandSandBoat lobby: Scholar 99 read as 20 and 99.
const CHR_INFO2_MAKE_MAIN_JOB_OFFSET: usize = 2;
const CHR_INFO2_MAKE_MAIN_JOB_LEVEL_OFFSET: usize = 29;
/// Bit 0 of this byte is bit 8 of the zone id. The local LandSandBoat lobby
/// sent 289 (Escha - Ru'Aun) as 33 at offset 28 and 1 here.
const CHR_INFO2_MAKE_ZONE_HIGH_OFFSET: usize = 35;

async fn parse_view_chr_info2(stream: &mut TcpStream) -> Result<Vec<CharSlot>> {
    tracing::debug!("lobby: waiting for chr_info2 packet on view socket");
    let mut size_bytes = [0u8; 4];
    stream
        .read_exact(&mut size_bytes)
        .await
        .context("reading lpkt_chr_info2 size header — server may not be sending chr_info2")?;
    let size = u32::from_le_bytes(size_bytes) as usize;
    if !(IXFF_HEADER_SIZE..=64 * 1024).contains(&size) {
        bail!("implausible lpkt_chr_info2 size {size}");
    }
    let mut rest = vec![0u8; size - 4];
    stream
        .read_exact(&mut rest)
        .await
        .context("reading lpkt_chr_info2 body")?;

    if rest.len() < CHR_INFO2_SLOTS_OFFSET {
        bail!("chr_info2 body too short ({})", rest.len());
    }
    let count = u32::from_le_bytes(
        rest[CHR_INFO2_COUNT_OFFSET..CHR_INFO2_COUNT_OFFSET + 4]
            .try_into()
            .unwrap(),
    ) as usize;

    let needed = CHR_INFO2_SLOTS_OFFSET + count * CHR_INFO2_SLOT_SIZE;
    if rest.len() < needed {
        bail!(
            "chr_info2 body short: have {} bytes, need {} for {} slot(s)",
            rest.len(),
            needed,
            count
        );
    }

    if tracing::enabled!(tracing::Level::TRACE) {
        let total = needed;
        let hex: String = rest[..rest.len().min(total)]
            .chunks(16)
            .enumerate()
            .map(|(i, chunk)| {
                let off = i * 16;
                let bytes: String = chunk.iter().map(|b| format!("{b:02x} ")).collect();
                format!("  {off:04x}: {bytes}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        tracing::trace!(count, total_bytes = rest.len(), "chr_info2 raw:\n{hex}");
    }
    let slots = (0..count)
        .map(|i| {
            let off = CHR_INFO2_SLOTS_OFFSET + i * CHR_INFO2_SLOT_SIZE;
            decode_chr_info2_slot(&rest[off..off + CHR_INFO2_SLOT_SIZE], i)
        })
        .collect::<Vec<_>>();
    for slot in &slots {
        tracing::debug!(
            char_id = slot.char_id,
            main_job = slot.main_job,
            main_job_level = slot.main_job_level,
            zone_id = slot.zone_id,
            "chr_info2 slot"
        );
    }
    Ok(slots)
}

/// One `chr_info2_sub2` record at roster position `roster_index`.
fn decode_chr_info2_slot(record: &[u8], roster_index: usize) -> CharSlot {
    let u16_at = |o: usize| u16::from_le_bytes([record[o], record[o + 1]]);
    let char_id = u32::from_le_bytes(record[0..4].try_into().unwrap());
    let status = u16_at(8);
    let text_at = |field: usize| {
        let bytes = &record[field..field + CHR_INFO2_SLOT_NAME_LEN];
        let nul = bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(CHR_INFO2_SLOT_NAME_LEN);
        String::from_utf8_lossy(&bytes[..nul]).into_owned()
    };
    let tc = CHR_INFO2_SLOT_MAKE_OFFSET;
    let grap = |i: usize| u16_at(tc + 12 + i * 2);
    let tag = |slot_idx: u16, raw: u16| -> u16 {
        (slot_idx << GRAP_ID_SLOT_SHIFT) | (raw & GRAP_ID_MODEL_MASK)
    };
    let zone_no = record[tc + 28];
    let zone_no2 = record[tc + CHR_INFO2_MAKE_ZONE_HIGH_OFFSET];
    CharSlot {
        roster_index,
        char_id,
        world_char_id: u16_at(CHR_INFO2_SLOT_WORLD_CHAR_ID_OFFSET),
        name: text_at(CHR_INFO2_SLOT_NAME_OFFSET),
        world_name: text_at(CHR_INFO2_SLOT_WORLD_NAME_OFFSET),
        status,
        race: (u16_at(tc) & CHR_INFO2_RACE_MASK) as u8,
        face: (u16_at(tc + 4) & CHR_INFO2_FACE_MASK) as u8,
        head: tag(1, grap(1)),
        body: tag(2, grap(2)),
        hands: tag(3, grap(3)),
        legs: tag(4, grap(4)),
        feet: tag(5, grap(5)),
        main: tag(6, grap(6)),
        sub: tag(7, grap(7)),
        ranged: 0,
        zone_id: u16::from(zone_no) | (u16::from(zone_no2 & ZONE_NO2_HIGH_BIT) << 8),
        main_job: record[tc + CHR_INFO2_MAKE_MAIN_JOB_OFFSET],
        main_job_level: record[tc + CHR_INFO2_MAKE_MAIN_JOB_LEVEL_OFFSET],
        rename_required: record[CHR_INFO2_SLOT_FLAGS_OFFSET] & SLOT_FLAG_RENAME != 0,
        race_change: record[CHR_INFO2_SLOT_FLAGS_OFFSET] & SLOT_FLAG_RACE_CHANGE != 0,
    }
}

/// Field offsets of the 0x0B lpkt_next_login the view socket answers the select
/// with: a 28-byte packet_t header then ffxi_id, ffxi_id_world,
/// character_name[16], server_id, server_ip, server_port
/// (vendor/server/src/login/login_packets.h lpkt_next_login).
const NEXT_LOGIN_CHAR_ID_OFFSET: usize = 28;
const NEXT_LOGIN_NAME_OFFSET: usize = 36;
const NEXT_LOGIN_NAME_LEN: usize = 16;
const NEXT_LOGIN_SERVER_IP_OFFSET: usize = 56;
const NEXT_LOGIN_SERVER_PORT_OFFSET: usize = 60;

async fn read_lpkt_next_login(
    stream: &mut TcpStream,
    char_id: u32,
    key3: &[u8; 20],
) -> Result<MapHandoff> {
    let mut size_bytes = [0u8; 4];
    stream
        .read_exact(&mut size_bytes)
        .await
        .context("reading lpkt_next_login size")?;
    let packet_size = u32::from_le_bytes(size_bytes);
    // A refused select, such as a duplicate login, answers with the shorter
    // error reply. Waiting for the full lpkt_next_login would time out.
    if packet_size as usize == VIEW_REPLY_ERROR_SIZE {
        let mut rest = [0u8; VIEW_REPLY_ERROR_SIZE - 4];
        stream
            .read_exact(&mut rest)
            .await
            .context("reading select error reply")?;
        let refusal = decode_view_error(&rest, "select")?;
        tracing::warn!(code = refusal.code, "lobby: select refused");
        return Err(refusal.into());
    }
    if packet_size != NEXT_LOGIN_PACKET_SIZE {
        bail!(
            "lpkt_next_login: unexpected packet_size {:#x} (want {:#x})",
            packet_size,
            NEXT_LOGIN_PACKET_SIZE
        );
    }
    let mut buf = vec![0u8; NEXT_LOGIN_PACKET_SIZE as usize];
    buf[0..4].copy_from_slice(&size_bytes);
    stream
        .read_exact(&mut buf[4..])
        .await
        .context("reading lpkt_next_login")?;
    let term = u32::from_le_bytes(buf[4..8].try_into().unwrap());
    if term != IXFF_TERMINATOR {
        bail!("lpkt_next_login: bad terminator {term:#x}");
    }
    let cmd = u32::from_le_bytes(buf[8..12].try_into().unwrap());
    if cmd != VIEW_RESP_NEXT_LOGIN {
        bail!("lpkt_next_login: unexpected command {cmd:#x}");
    }

    let resp_char_id = u32::from_le_bytes(
        buf[NEXT_LOGIN_CHAR_ID_OFFSET..NEXT_LOGIN_CHAR_ID_OFFSET + 4]
            .try_into()
            .unwrap(),
    );
    if resp_char_id != char_id {
        bail!("lpkt_next_login char_id {resp_char_id:#x} != requested {char_id:#x}");
    }

    let name_bytes = &buf[NEXT_LOGIN_NAME_OFFSET..NEXT_LOGIN_NAME_OFFSET + NEXT_LOGIN_NAME_LEN];
    let nul = name_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(NEXT_LOGIN_NAME_LEN);
    let character_name = String::from_utf8_lossy(&name_bytes[..nul]).into_owned();

    let server_ip = u32::from_le_bytes(
        buf[NEXT_LOGIN_SERVER_IP_OFFSET..NEXT_LOGIN_SERVER_IP_OFFSET + 4]
            .try_into()
            .unwrap(),
    );
    let server_port = u32::from_le_bytes(
        buf[NEXT_LOGIN_SERVER_PORT_OFFSET..NEXT_LOGIN_SERVER_PORT_OFFSET + 4]
            .try_into()
            .unwrap(),
    ) as u16;

    Ok(MapHandoff {
        char_id,
        character_name,
        world_name: String::new(),
        server_ip,
        server_port,
        session_key_seed: *key3,
        login: LoginMasks::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::sign_in_tests::serve_sign_in;
    use super::*;
    use crate::auth_client::LobbyAuthCode;
    use crate::lobby_wire::HEADER_IDENTIFIER_OFFSET;
    use ffxi_proto::md5::md5;
    use tokio::net::TcpListener;

    #[test]
    fn the_expansion_notice_needs_a_registered_bit_the_install_lacks() {
        let masks = |registered| LoginMasks {
            server: LobbyKey {
                excode_server: registered,
                ..Default::default()
            },
            installed: 0x0FFF,
        };
        assert!(masks(0x3FFF).expansion_notice_due());
        assert!(!masks(0x0FFF).expansion_notice_due());
        assert!(
            !masks(0x0001).expansion_notice_due(),
            "unregistered is silent"
        );
        let add_on_scenarios_missing = LoginMasks {
            installed: 0x001F,
            ..masks(0x07FF)
        };
        assert!(!add_on_scenarios_missing.expansion_notice_due());
    }

    #[test]
    fn the_roster_counts_empty_slots_as_unused_content_ids() {
        let slot = |char_id, name: &str| CharSlot {
            char_id,
            name: name.to_owned(),
            ..CharSlot::default()
        };
        let (chars, content_ids, _) = roster(vec![
            slot(28, "Lobbykone"),
            slot(0, ""),
            slot(29, "Lobbyktwo"),
            slot(5, " "),
        ]);
        assert_eq!(content_ids, 4);
        assert_eq!(
            chars.iter().map(|c| c.char_id).collect::<Vec<_>>(),
            [28, 29]
        );
    }

    fn lsb_wire(session_hash: [u8; 16]) -> LobbyWire {
        LobbyWire::LandSandBoat {
            session_hash,
            md5_key: 0,
            file_sum: 0,
        }
    }

    fn pol_session() -> AuthSession {
        let mut code = [0u8; LOBBY_AUTH_CODE_LEN];
        for (i, b) in code.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(3).wrapping_add(1);
        }
        AuthSession {
            account_id: 1,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode(code),
        }
    }

    fn md5_with_identifier_nulled(packet: &[u8]) -> [u8; 16] {
        let mut nulled = packet.to_vec();
        nulled[HEADER_IDENTIFIER_OFFSET..HEADER_IDENTIFIER_OFFSET + 16].fill(0);
        ffxi_proto::md5::md5(&nulled)
    }

    pub(super) const ROSTER_CHAR_ID: u32 = 0x0100_1234;
    const CHAR_ID_FLIP: u32 = 0xFF;
    const UNOWNED_CHAR_ID: u32 = ROSTER_CHAR_ID ^ CHAR_ID_FLIP;
    pub(super) const ROSTER_CHAR_NAME: &str = "Bravo";
    pub(super) const SESSION_HASH: [u8; 16] = [0x5A; 16];
    pub(super) const KEY3: [u8; 20] = [0x11; 20];
    pub(super) const EXPECTED_MAP_SEED: [u8; 20] = [
        0xda, 0x3e, 0x47, 0xef, 0xef, 0x64, 0x09, 0x70, 0x73, 0x0e, 0x56, 0xd1, 0xaa, 0x4a, 0xa9,
        0xc1, 0x58, 0xe0, 0x5d, 0xad,
    ];
    const HANDOFF_SERVER_IP: u32 = 0x0100_007F;
    const HANDOFF_SERVER_PORT: u16 = ffxi_proto::map::MAP_PORT;
    pub(super) const DATA_ACK_SELECT: [u8; 5] = [DATA_RESP_SELECT_ACK, 0, 0, 0, 0];

    pub(super) const ROSTER_WORLD: &str = "Testworld";

    pub(super) fn slot(char_id: u32, name: &str) -> CharSlot {
        CharSlot {
            roster_index: 0,
            char_id,
            world_char_id: 0,
            name: name.to_owned(),
            world_name: ROSTER_WORLD.to_owned(),
            status: 0,
            race: 0,
            face: 0,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
            zone_id: 0,
            main_job: 0,
            main_job_level: 0,
            rename_required: false,
            race_change: false,
        }
    }

    fn select_name(packet: &[u8]) -> String {
        let field =
            &packet[VIEW_SELECT_NAME_OFFSET..VIEW_SELECT_NAME_OFFSET + VIEW_SELECT_NAME_LEN];
        let nul = field
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(VIEW_SELECT_NAME_LEN);
        String::from_utf8_lossy(&field[..nul]).into_owned()
    }

    fn select_char_id(packet: &[u8]) -> u32 {
        u32::from_le_bytes(
            packet[VIEW_SELECT_CHAR_ID_OFFSET..VIEW_SELECT_CHAR_ID_OFFSET + 4]
                .try_into()
                .unwrap(),
        )
    }

    pub(super) fn chr_info2_packet(slots: &[CharSlot]) -> Vec<u8> {
        let body_len = CHR_INFO2_SLOTS_OFFSET + slots.len() * CHR_INFO2_SLOT_SIZE;
        let mut buf = vec![0u8; 4 + body_len];
        let size = buf.len() as u32;
        buf[0..4].copy_from_slice(&size.to_le_bytes());
        let body = &mut buf[4..];
        body[CHR_INFO2_COUNT_OFFSET..CHR_INFO2_COUNT_OFFSET + 4]
            .copy_from_slice(&(slots.len() as u32).to_le_bytes());
        for (i, s) in slots.iter().enumerate() {
            let off = CHR_INFO2_SLOTS_OFFSET + i * CHR_INFO2_SLOT_SIZE;
            body[off..off + 4].copy_from_slice(&s.char_id.to_le_bytes());
            let world_id_at = off + CHR_INFO2_SLOT_WORLD_CHAR_ID_OFFSET;
            body[world_id_at..world_id_at + 2].copy_from_slice(&s.world_char_id.to_le_bytes());
            body[off + CHR_INFO2_SLOT_FLAGS_OFFSET] = (u8::from(s.rename_required)
                * SLOT_FLAG_RENAME)
                | (u8::from(s.race_change) * SLOT_FLAG_RACE_CHANGE);
            let name = s.name.as_bytes();
            let n = name.len().min(CHR_INFO2_SLOT_NAME_LEN - 1);
            let name_off = off + CHR_INFO2_SLOT_NAME_OFFSET;
            body[name_off..name_off + n].copy_from_slice(&name[..n]);
            let world = s.world_name.as_bytes();
            let world_off = off + CHR_INFO2_SLOT_WORLD_NAME_OFFSET;
            body[world_off..world_off + world.len()].copy_from_slice(world);
            let make = off + CHR_INFO2_SLOT_MAKE_OFFSET;
            body[make + CHR_INFO2_MAKE_MAIN_JOB_OFFSET] = s.main_job;
            body[make + CHR_INFO2_MAKE_MAIN_JOB_LEVEL_OFFSET] = s.main_job_level;
            body[make + 28] = (s.zone_id & 0xFF) as u8;
            body[make + CHR_INFO2_MAKE_ZONE_HIGH_OFFSET] = (s.zone_id >> 8) as u8;
        }
        buf
    }

    #[test]
    fn a_slot_reads_its_main_job_level_and_area() {
        let mut want = slot(9, "Shadecheck");
        want.main_job = 3;
        want.main_job_level = 99;
        want.zone_id = 289;
        let packet = chr_info2_packet(std::slice::from_ref(&want));
        let body = &packet[4..];
        let got = decode_chr_info2_slot(
            &body[CHR_INFO2_SLOTS_OFFSET..CHR_INFO2_SLOTS_OFFSET + CHR_INFO2_SLOT_SIZE],
            0,
        );
        assert_eq!(got.name, "Shadecheck");
        assert_eq!(got.world_name, ROSTER_WORLD);
        assert_eq!((got.main_job, got.main_job_level), (3, 99));
        assert_eq!(got.zone_id, 289);
    }

    #[test]
    fn a_slot_reads_its_rename_and_race_change_flags() {
        for (rename, race_change) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut want = slot(9, "Shadecheck");
            want.rename_required = rename;
            want.race_change = race_change;
            let packet = chr_info2_packet(std::slice::from_ref(&want));
            let body = &packet[4..];
            let got = decode_chr_info2_slot(
                &body[CHR_INFO2_SLOTS_OFFSET..CHR_INFO2_SLOTS_OFFSET + CHR_INFO2_SLOT_SIZE],
                0,
            );
            assert_eq!(
                (got.rename_required, got.race_change),
                (rename, race_change)
            );
        }
    }

    #[test]
    fn the_rename_request_puts_the_id_at_28_and_the_name_at_36() {
        let mut wire = lsb_wire(SESSION_HASH);
        let packet = build_view_rename(ROSTER_CHAR_ID, 0, "Newname", &mut wire);
        assert_eq!(packet.len(), 0x44);
        assert_eq!(packet[0..4], 0x44u32.to_le_bytes());
        assert_eq!(packet[8..12], 0x28u32.to_le_bytes());
        assert_eq!(packet[28..32], ROSTER_CHAR_ID.to_le_bytes());
        assert_eq!(&packet[36..44], b"Newname\0");
        assert_eq!(packet[HEADER_IDENTIFIER_OFFSET..][..16], SESSION_HASH);
    }

    #[tokio::test]
    async fn a_refused_rename_keeps_the_handle_and_a_good_one_refreshes_the_roster() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let mut flagged = slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME);
        flagged.rename_required = true;
        let roster = vec![flagged];
        let server = tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (mut data, _) = data.accept().await.unwrap();
            serve_sign_in(&mut view, &mut data, &roster).await;
            let mut req_charlist = [0u8; IXFF_HEADER_SIZE];

            let mut rename = [0u8; RENAME_PACKET_SIZE as usize];
            view.read_exact(&mut rename).await.unwrap();
            view.write_all(&view_error_packet(lobby_error::CHARACTER_NAME_UNAVAILABLE))
                .await
                .unwrap();
            view.read_exact(&mut rename).await.unwrap();
            view.write_all(&view_ok_packet()).await.unwrap();
            data.read_exact(&mut req_charlist).await.unwrap();
            data.write_all(&charlist_packet(1)).await.unwrap();
            view.write_all(&chr_info2_packet(&[slot(ROSTER_CHAR_ID, "Newname")]))
                .await
                .unwrap();
        });
        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let handle = LobbyClient::new("127.0.0.1", data_port, view_port)
            .open(&auth)
            .await
            .unwrap();
        assert!(handle.chars()[0].rename_required);
        let handle = match handle
            .rename_character(&auth, ROSTER_CHAR_ID, "Taken")
            .await
            .unwrap()
        {
            RenameOutcome::Refused { handle, refusal } => {
                assert_eq!(refusal.code, lobby_error::CHARACTER_NAME_UNAVAILABLE);
                handle
            }
            RenameOutcome::Renamed(_) => panic!("the taken name must be refused"),
        };
        match handle
            .rename_character(&auth, ROSTER_CHAR_ID, "Newname")
            .await
            .unwrap()
        {
            RenameOutcome::Renamed(handle) => {
                assert_eq!(handle.chars()[0].name, "Newname");
                assert!(!handle.chars()[0].rename_required);
            }
            RenameOutcome::Refused { .. } => panic!("the second name must be accepted"),
        }
        server.await.unwrap();
    }

    pub(super) fn charlist_packet(count: u8) -> Vec<u8> {
        let mut buf = vec![0u8; DATA_CHARLIST_SIZE];
        buf[0] = 0x03;
        buf[1] = count;
        buf
    }

    #[test]
    fn vanilla_charlist_advertises_no_caps() {
        // vendor/server/src/login/data_session.cpp zero-inits uList and only
        // writes [0], [1] and the 16-byte entries — [2..10) stay zero.
        assert_eq!(parse_server_caps(&charlist_packet(2)), 0);
    }

    #[test]
    fn patched_charlist_echoes_key_and_caps() {
        let mut buf = charlist_packet(2);
        buf[CAP_KEY_OFFSET..CAP_WORD_OFFSET].copy_from_slice(&KULUU_CAP_KEY.to_le_bytes());
        let caps = CAP_SKIP_INTRO_CS | (1 << 3);
        buf[CAP_WORD_OFFSET..CAP_WORD_OFFSET + 4].copy_from_slice(&caps.to_le_bytes());
        assert_eq!(parse_server_caps(&buf), caps);
    }

    #[test]
    fn foreign_key_in_cap_slot_is_not_our_echo() {
        let mut buf = charlist_packet(0);
        buf[CAP_KEY_OFFSET..CAP_WORD_OFFSET].copy_from_slice(&999u32.to_le_bytes());
        buf[CAP_WORD_OFFSET..CAP_WORD_OFFSET + 4].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(parse_server_caps(&buf), 0);
    }

    pub(super) const FAKE_EXCODE_SERVER: u32 = (expansion_display::RISE_OF_ZILART
        | expansion_display::CHAINS_OF_PROMATHIA
        | expansion_display::BASE_GAME) as u32;

    pub(super) fn key_packet(excode_server: u32) -> Vec<u8> {
        let mut buf = vec![0u8; KEY_PACKET_SIZE];
        buf[0..4].copy_from_slice(&(KEY_PACKET_SIZE as u32).to_le_bytes());
        buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
        buf[8..12].copy_from_slice(&VIEW_RESP_KEY.to_le_bytes());
        buf[KEY_OFFSET..KEY_OFFSET + 4].copy_from_slice(&0xAD5D_E04Fu32.to_le_bytes());
        buf[KEY_EXCODE_SERVER_OFFSET..KEY_EXCODE_SERVER_OFFSET + 4]
            .copy_from_slice(&excode_server.to_le_bytes());
        buf
    }

    /// research/XiPackets/lobby/C2S_0x0026_RequestLobbyLogin.md example packet
    /// (session-specific bytes replaced): the fields the lobby reads sit where
    /// retail puts them.
    /// Identified binary (static read): docs/reference-citation-protocol-lobby-contracts.json.
    #[test]
    fn lobby_login_matches_the_retail_layout() {
        let hash = [0x48u8; 16];
        let buf = build_lobby_login(&lsb_wire(hash), "30220329_2", 0x0FFF);
        assert_eq!(buf.len(), 0x98);
        assert_eq!(&buf[0..4], &[0x98, 0, 0, 0]);
        assert_eq!(&buf[4..8], b"IXFF");
        assert_eq!(&buf[8..12], &[0x26, 0, 0, 0]);
        assert_eq!(&buf[12..28], &hash);
        assert_eq!(&buf[0x1C..0x2C], &[0u8; 16], "pol_account is nulled");
        assert_eq!(&buf[0x2C..0x34], &[5, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&buf[0x74..0x7F], b"30220329_2\0");
        assert_eq!(&buf[0x84..0x88], &[0xFF, 0x0F, 0, 0]);
        assert_eq!(&buf[0x88..0x98], &[0u8; 16]);
        // The reference leaves its own stale memory in the auth-code tail and
        // in the last version byte; Kuluu sends zeros there
        // (docs/lobby-login-bytes.md).
        assert_eq!(&buf[0x68..0x74], &[0u8; 12]);
        assert_eq!(buf[0x83], 0);
        // LSB reads six bytes at 0x74 and pads; an overlong stamp cannot spill
        // past the 16-byte field.
        let long = build_lobby_login(&lsb_wire(hash), "30220329_2_this_is_too_long", 0);
        assert_eq!(long[0x74 + LOBBY_LOGIN_VERSION_LEN - 1], 0);
        assert_eq!(&long[0x84..0x88], &[0, 0, 0, 0]);
    }

    #[test]
    fn excode_client_falls_back_to_the_full_known_set_when_the_probe_fails() {
        assert_eq!(choose_excode_client(None), expansion_display::ALL_KNOWN);
        let partial = expansion_display::BASE_GAME | expansion_display::RISE_OF_ZILART;
        assert_eq!(choose_excode_client(Some(partial)), partial);
    }

    #[test]
    fn lobby_login_carries_the_probed_excode_client() {
        let partial = expansion_display::BASE_GAME
            | expansion_display::RISE_OF_ZILART
            | expansion_display::CHAINS_OF_PROMATHIA;
        let buf = build_lobby_login(&lsb_wire(SESSION_HASH), "30230905_0", partial);
        assert_eq!(
            &buf[LOBBY_LOGIN_EXCODE_OFFSET..LOBBY_LOGIN_EXCODE_OFFSET + 4],
            &u32::from(partial).to_le_bytes()
        );
        assert_eq!(
            expansion_names(u32::from(partial)),
            vec!["BASE_GAME", "RISE_OF_ZILART", "CHAINS_OF_PROMATHIA"]
        );
    }

    #[tokio::test]
    async fn open_sends_the_configured_excode_client() {
        let configured = expansion_display::BASE_GAME
            | expansion_display::RISE_OF_ZILART
            | expansion_display::WINGS_OF_THE_GODDESS;
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (_data, _) = data.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            let seen = u32::from_le_bytes(
                login[LOBBY_LOGIN_EXCODE_OFFSET..LOBBY_LOGIN_EXCODE_OFFSET + 4]
                    .try_into()
                    .unwrap(),
            );
            tx.send(seen).unwrap();
        });
        let auth = AuthSession {
            account_id: 1,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let _ = LobbyClient::new("127.0.0.1", data_port, view_port)
            .with_version_code(Some("30230905_0".into()))
            .with_excode_client(Some(configured))
            .open(&auth)
            .await;
        assert_eq!(rx.await.unwrap(), u32::from(configured));
    }

    #[tokio::test]
    async fn open_sends_the_handed_off_auth_code_where_retail_reads_it() {
        let auth = pol_session();
        let code = auth.auth_code.0;
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (_data, _) = data.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            tx.send(login).unwrap();
        });
        let _ = LobbyClient::new("127.0.0.1", data_port, view_port)
            .with_version_code(Some("30230905_0".into()))
            .with_excode_client(Some(expansion_display::ALL_KNOWN))
            .with_file_sum(Some(0x74F0_058F))
            .open(&auth)
            .await;
        let login = rx.await.unwrap();
        assert_eq!(
            &login
                [LOBBY_LOGIN_AUTH_CODE_OFFSET..LOBBY_LOGIN_AUTH_CODE_OFFSET + LOBBY_AUTH_CODE_LEN],
            &code
        );
        assert_eq!(login[LOBBY_LOGIN_VERSION_OFFSET], b'3');
        assert_eq!(
            &login[12..28],
            &md5_with_identifier_nulled(&login),
            "a PlayOnline session seals the header with the packet MD5, not the passwd"
        );
        assert_eq!(&login[0x1C..0x2C], &[0u8; 16], "pol_account is nulled");
    }

    /// The 0x07 a PlayOnline session sends is retail's 0x58-byte layout:
    /// passwd, DLL hash index and authcode checksum after the name
    /// (research/XiPackets/lobby/C2S_0x0007_RequestSelectChr.md), and an MD5
    /// header.
    /// Identified binary (static read): docs/reference-citation-protocol-lobby-contracts.json.
    #[test]
    fn a_playonline_select_carries_the_retail_passwd_and_checksum() {
        let mut wire = LobbyWire::for_session(&pol_session(), Some(0x74F0_058F)).unwrap();
        wire.on_login_good(0xAD5D_E04F);
        let mut expected = wire.clone();
        let packet = build_view_select(ROSTER_CHAR_ID, ROSTER_CHAR_NAME, &mut wire);

        assert_eq!(packet.len(), VIEW_SELECT_PACKET_SIZE as usize);
        assert_eq!(select_char_id(&packet), ROSTER_CHAR_ID);
        assert_eq!(select_name(&packet), ROSTER_CHAR_NAME);
        let passwd = expected.next_passwd();
        assert_eq!(
            &packet[VIEW_SELECT_PASSWD_OFFSET..VIEW_SELECT_PASSWD_OFFSET + PASSWD_LEN],
            &passwd
        );
        assert_eq!(
            &packet[VIEW_SELECT_DLL_HASH_OFFSET..VIEW_SELECT_DLL_HASH_OFFSET + 4],
            &SELECT_DLL_HASH_INDEX.to_le_bytes()
        );
        assert_eq!(
            &packet[VIEW_SELECT_CHECKSUM_OFFSET..VIEW_SELECT_CHECKSUM_OFFSET + PASSWD_LEN],
            &expected.select_checksum(&passwd, ROSTER_CHAR_ID)
        );
        assert_eq!(&packet[12..28], &md5_with_identifier_nulled(&packet));
        assert_eq!(wire, expected, "one md5key step per passwd use");
    }

    /// docs/lobby-login-bytes.md, LandSandBoat 0x07: the same 0x58-byte layout,
    /// with a session-hash header and an all-zero authCode in the checksum.
    #[test]
    fn a_landsandboat_select_is_the_long_form() {
        const LOGIN_KEY: u32 = 0xAD5D_E04F;
        const FILE_SUM: u32 = 0x74F0_058F;
        let auth = AuthSession {
            account_id: 9,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let mut wire = LobbyWire::for_session(&auth, Some(FILE_SUM)).unwrap();
        wire.on_login_good(LOGIN_KEY);
        let packet = build_view_select(ROSTER_CHAR_ID, ROSTER_CHAR_NAME, &mut wire);

        let mut passwd_input = md5(&SESSION_HASH).to_vec();
        passwd_input.extend_from_slice(&(LOGIN_KEY + 1).to_le_bytes());
        let passwd = md5(&passwd_input);
        let mut checksum_input = vec![0u8; LOBBY_AUTH_CODE_LEN];
        checksum_input.extend_from_slice(&passwd);
        checksum_input.extend_from_slice(&3u32.to_le_bytes());
        checksum_input.extend_from_slice(&FILE_SUM.to_le_bytes());
        checksum_input.extend_from_slice(&ROSTER_CHAR_ID.to_le_bytes());

        let mut expected = vec![0u8; 0x58];
        expected[..4].copy_from_slice(&[0x58, 0, 0, 0]);
        expected[4..8].copy_from_slice(b"IXFF");
        expected[8] = 0x07;
        expected[0x0C..0x1C].copy_from_slice(&SESSION_HASH);
        expected[0x1C..0x20].copy_from_slice(&ROSTER_CHAR_ID.to_le_bytes());
        expected[0x20..0x24].copy_from_slice(&(ROSTER_CHAR_ID & 0xFFFF).to_le_bytes());
        expected[0x24..0x24 + ROSTER_CHAR_NAME.len()].copy_from_slice(ROSTER_CHAR_NAME.as_bytes());
        expected[0x34..0x44].copy_from_slice(&passwd);
        expected[0x44..0x48].copy_from_slice(&[3, 0, 0, 0]);
        expected[0x48..0x58].copy_from_slice(&md5(&checksum_input));
        assert_eq!(packet, expected);
    }

    fn named(name: &str) -> CharCreateSpec {
        CharCreateSpec {
            name: name.into(),
            race: 1,
            job: 1,
            nation: 0,
            size: 0,
            face: 0,
            world_name: String::new(),
            gold_world_pass: String::new(),
            skip_intro_cs: 0,
        }
    }

    #[test]
    fn the_name_check_carries_the_slot_name_world_and_pass() {
        let spec = CharCreateSpec {
            world_name: "Kuluutwo".into(),
            gold_world_pass: "3100001501".into(),
            ..named("Zqwvab")
        };
        let buf = build_view_name_check(900_901, &spec, &mut lsb_wire(SESSION_HASH));
        assert_eq!(buf.len(), 0x60);
        assert_eq!(&buf[..4], &0x60u32.to_le_bytes());
        assert_eq!(&buf[0x1C..0x20], &900_901u32.to_le_bytes());
        assert_eq!(&buf[0x20..0x30], b"Zqwvab\0\0\0\0\0\0\0\0\0\0");
        assert_ne!(&buf[0x30..0x40], &[0u8; 16]);
        assert_eq!(&buf[0x40..0x50], b"Kuluutwo\0\0\0\0\0\0\0\0");
        assert_eq!(&buf[0x50..0x60], b"3100001501\0\xFF\xFF\xFF\xFF\0");
        let empty = build_view_name_check(0, &named("Zqwvab"), &mut lsb_wire(SESSION_HASH));
        assert_eq!(&empty[0x40..0x50], &[0u8; 16]);
        assert_eq!(
            &empty[0x50..0x60],
            b"\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0"
        );
    }

    /// The header and passwd an LSB view request of `size` bytes and command `command` carries.
    fn expected_request(size: usize, command: u8, passwd_offset: usize) -> Vec<u8> {
        let mut expected = vec![0u8; size];
        expected[..4].copy_from_slice(&(size as u32).to_le_bytes());
        expected[4..8].copy_from_slice(b"IXFF");
        expected[8] = command;
        expected[0x0C..0x1C].copy_from_slice(&SESSION_HASH);
        let passwd = lsb_wire(SESSION_HASH).next_passwd();
        expected[passwd_offset..passwd_offset + PASSWD_LEN].copy_from_slice(&passwd);
        expected
    }

    #[test]
    fn the_name_check_request_matches_the_observed_bytes() {
        let spec = CharCreateSpec {
            world_name: "Kuluutwo".into(),
            ..named("Zqwvab")
        };
        let mut expected = expected_request(0x60, 0x22, 0x30);
        expected[0x1C..0x20].copy_from_slice(&37u32.to_le_bytes());
        expected[0x20..0x26].copy_from_slice(b"Zqwvab");
        expected[0x40..0x48].copy_from_slice(b"Kuluutwo");
        expected[0x51..0x5F].fill(0xFF);
        assert_eq!(
            build_view_name_check(37, &spec, &mut lsb_wire(SESSION_HASH)),
            expected
        );
    }

    /// A Galka, face 6, hair B, size L, Black Mage of Windurst.
    #[test]
    fn the_create_request_matches_the_observed_bytes() {
        let spec = CharCreateSpec {
            race: 8,
            job: 4,
            nation: 2,
            size: 2,
            face: 11,
            ..named("Zqwvab")
        };
        let mut expected = expected_request(0x90, 0x21, 0x20);
        expected[0x1C..0x20].copy_from_slice(&37u32.to_le_bytes());
        #[rustfmt::skip]
        let block: [u8; 30] = [
            8, 0, 4, 0, 5, 0, 2, 0, 1, 2, 0, 0,
            0x0b, 0x08, 0x00, 0x10, 0x08, 0x20, 0x08, 0x30,
            0x08, 0x40, 0x08, 0x50, 0x00, 0x60, 0x00, 0x70,
            0, 1,
        ];
        expected[0x30..0x4E].copy_from_slice(&block);
        assert_eq!(
            build_view_register_char(37, &spec, 0, &mut lsb_wire(SESSION_HASH)),
            expected
        );
        expected[0x3A] = 1;
        assert_eq!(
            build_view_register_char(37, &spec, 1, &mut lsb_wire(SESSION_HASH)),
            expected
        );
    }

    #[test]
    fn the_delete_request_matches_the_observed_bytes() {
        let mut expected = expected_request(0x34, 0x14, 0x24);
        expected[0x1C..0x20].copy_from_slice(&900_901u32.to_le_bytes());
        expected[0x20..0x24].copy_from_slice(&37u32.to_le_bytes());
        assert_eq!(
            build_delete_char(900_901, 37, &mut lsb_wire(SESSION_HASH)),
            expected
        );
    }

    #[test]
    fn create_and_delete_packets_carry_the_passwd_for_both_lobbies() {
        let mut pol = LobbyWire::for_session(&pol_session(), Some(0x74F0_058F)).unwrap();
        pol.on_login_good(1);
        let mut lsb = lsb_wire(SESSION_HASH);

        let name = build_view_name_check(0, &named("Alpha"), &mut pol);
        assert_eq!(name.len(), NAME_CHECK_PACKET_SIZE as usize);
        assert_ne!(
            &name[NAME_CHECK_PASSWD_OFFSET..NAME_CHECK_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );
        assert_eq!(&name[12..28], &md5_with_identifier_nulled(&name));
        let name = build_view_name_check(0, &named("Alpha"), &mut lsb);
        assert_ne!(
            &name[NAME_CHECK_PASSWD_OFFSET..NAME_CHECK_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );
        assert_eq!(&name[12..28], &SESSION_HASH);

        let reg = build_view_register_char(1, &named("Alpha"), 0, &mut pol);
        assert_ne!(
            &reg[REGISTER_CHAR_PASSWD_OFFSET..REGISTER_CHAR_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );
        let reg = build_view_register_char(1, &named("Alpha"), 0, &mut lsb);
        assert_ne!(
            &reg[REGISTER_CHAR_PASSWD_OFFSET..REGISTER_CHAR_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );

        let del = build_delete_char(7, 0, &mut pol);
        assert_eq!(del.len(), DELETE_CHAR_PACKET_SIZE as usize);
        assert_ne!(
            &del[DELETE_CHAR_PASSWD_OFFSET..DELETE_CHAR_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );
        assert_eq!(&del[28..32], &7u32.to_le_bytes());
        let del = build_delete_char(7, 0, &mut lsb);
        assert_ne!(
            &del[DELETE_CHAR_PASSWD_OFFSET..DELETE_CHAR_PASSWD_OFFSET + PASSWD_LEN],
            &[0u8; 16]
        );
        assert_eq!(&del[12..28], &SESSION_HASH);
    }

    #[test]
    fn lsb_sessions_leave_the_auth_code_zero() {
        let wire = LobbyWire::LandSandBoat {
            session_hash: SESSION_HASH,
            md5_key: 0,
            file_sum: 0,
        };
        let buf = build_lobby_login(&wire, "30230905_0", 0);
        assert_eq!(&buf[12..28], &SESSION_HASH);
        assert!(buf
            [LOBBY_LOGIN_AUTH_CODE_OFFSET..LOBBY_LOGIN_AUTH_CODE_OFFSET + LOBBY_AUTH_CODE_LEN]
            .iter()
            .all(|b| *b == 0));
        assert_eq!(
            LOBBY_LOGIN_AUTH_CODE_OFFSET + LOBBY_AUTH_CODE_LEN,
            LOBBY_LOGIN_VERSION_OFFSET
        );
    }

    /// research/XiPackets/lobby/S2C_0x0005_ResponseKey.md example packet.
    #[test]
    fn key_reply_parses_the_retail_example() {
        let mut buf = [0u8; KEY_PACKET_SIZE];
        buf.copy_from_slice(&key_packet(0x0FFF));
        buf[KEY_OFFSET..KEY_OFFSET + 4].copy_from_slice(&[0xBB, 0x87, 0x75, 0xCF]);
        buf[KEY_EXCODE_SERVER2_OFFSET..KEY_EXCODE_SERVER2_OFFSET + 4]
            .copy_from_slice(&[1, 0, 0, 0]);
        let key = parse_key_reply(&buf).unwrap();
        assert_eq!(key.key, 0xCF75_87BB);
        assert_eq!(key.excode_server, 0x0FFF);
        assert_eq!(key.excode_server2, 0x0001);
        assert_eq!(key.expansion_names().len(), 12);
        assert_eq!(key.feature_names(), vec!["SECURE_TOKEN"]);
        buf[KEY_EXCODE_SERVER_OFFSET + 2] = 0x01;
        assert_eq!(
            parse_key_reply(&buf).unwrap().excode_server,
            0x0001_0FFF,
            "the wire field is 32 bits wide; the high half is kept"
        );
        buf[8] = 0x04;
        assert!(parse_key_reply(&buf).is_err());
    }

    /// vendor/server/src/login/view_session.cpp view_session::read_func case
    /// 0x26 under a fatal version lock: generateErrorMessage(GAMES_DATA_HAS_BEEN_UPDATED).
    #[tokio::test]
    async fn version_lock_rejection_is_a_typed_non_retryable_error() {
        use crate::auth_client::is_auth_rejected;
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (_data, _) = data.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            assert_eq!(&login[0x74..0x7E], b"30230905_0");
            let mut err = vec![0u8; VIEW_REPLY_ERROR_SIZE];
            err[0] = VIEW_REPLY_ERROR_SIZE as u8;
            err[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
            err[8] = 0x04;
            err[VIEW_ERROR_CODE_OFFSET..VIEW_ERROR_CODE_OFFSET + 2]
                .copy_from_slice(&lobby_error::GAMES_DATA_HAS_BEEN_UPDATED.to_le_bytes());
            view.write_all(&err).await.unwrap();
        });
        let auth = AuthSession {
            account_id: 1,
            session_hash: [7u8; 16],
            auth_code: LobbyAuthCode::NONE,
        };
        let err = match LobbyClient::new("127.0.0.1", data_port, view_port)
            .with_version_code(Some("30230905_0".into()))
            .open(&auth)
            .await
        {
            Ok(_) => panic!("a version-lock refusal must fail the open"),
            Err(e) => e,
        };
        assert!(is_auth_rejected(&err), "{err:#}");
        assert_eq!(
            LobbyRefusal::of(&err).map(|r| r.code),
            Some(lobby_error::GAMES_DATA_HAS_BEEN_UPDATED)
        );
    }

    fn view_ok_packet() -> Vec<u8> {
        let mut ok = vec![0u8; VIEW_REPLY_RESULT_SIZE];
        ok[0] = VIEW_REPLY_RESULT_SIZE as u8;
        ok[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
        ok[8] = 0x03;
        ok
    }

    /// A refused name hands the open handle back. The next name goes out
    /// on the same view socket and registers, with no new lobby login.
    #[tokio::test]
    async fn a_refused_name_keeps_the_handle_for_another_name() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let roster = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)];
        let server = tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (mut data, _) = data.accept().await.unwrap();
            serve_sign_in(&mut view, &mut data, &roster).await;
            let mut req_charlist = [0u8; IXFF_HEADER_SIZE];

            let mut check = [0u8; NAME_CHECK_PACKET_SIZE as usize];
            view.read_exact(&mut check).await.unwrap();
            view.write_all(&view_error_packet(lobby_error::CHARACTER_NAME_UNAVAILABLE))
                .await
                .unwrap();
            view.read_exact(&mut check).await.unwrap();
            view.write_all(&view_ok_packet()).await.unwrap();
            let mut register = [0u8; REGISTER_CHAR_PACKET_SIZE as usize];
            view.read_exact(&mut register).await.unwrap();
            view.write_all(&view_ok_packet()).await.unwrap();
            data.read_exact(&mut req_charlist).await.unwrap();
            let grown = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME), slot(7, "Newname")];
            data.write_all(&charlist_packet(2)).await.unwrap();
            view.write_all(&chr_info2_packet(&grown)).await.unwrap();
        });
        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let handle = LobbyClient::new("127.0.0.1", data_port, view_port)
            .open(&auth)
            .await
            .unwrap();
        let spec = named;
        let handle = match handle
            .create_character(&auth, &spec("Taken"))
            .await
            .unwrap()
        {
            CharCreateOutcome::NameRefused { handle, refusal } => {
                assert_eq!(refusal.code, lobby_error::CHARACTER_NAME_UNAVAILABLE);
                handle
            }
            CharCreateOutcome::Created(_) => panic!("the taken name must be refused"),
        };
        match handle
            .create_character(&auth, &spec("Newname"))
            .await
            .unwrap()
        {
            CharCreateOutcome::Created(handle) => assert_eq!(handle.chars().len(), 2),
            CharCreateOutcome::NameRefused { .. } => panic!("the second name must register"),
        }
        server.await.unwrap();
    }

    pub(super) fn view_error_packet(code: u16) -> Vec<u8> {
        let mut err = vec![0u8; VIEW_REPLY_ERROR_SIZE];
        err[0] = VIEW_REPLY_ERROR_SIZE as u8;
        err[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
        err[8] = VIEW_REPLY_ERROR_RESULT;
        err[VIEW_ERROR_CODE_OFFSET..VIEW_ERROR_CODE_OFFSET + 2]
            .copy_from_slice(&code.to_le_bytes());
        err
    }

    /// A duplicate login is refused after the 0xA2 handoff with an error
    /// reply in place of lpkt_next_login. The select fails at once with the
    /// typed code instead of waiting out the 20 s timeout.
    #[tokio::test]
    async fn a_refused_select_returns_its_code_without_the_timeout() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let roster = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)];
        let server = tokio::spawn(fake_lobby(view, data, roster, Some(201)));
        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let started = std::time::Instant::now();
        let err = LobbyClient::new("127.0.0.1", data_port, view_port)
            .handshake(&auth, ROSTER_CHAR_ID, 0, KEY3)
            .await
            .expect_err("a refused select must fail");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let refusal = LobbyRefusal::of(&err).expect("typed refusal");
        assert_eq!(refusal.code, 201);
        assert_eq!(refusal.ffxi_error_number(), 3201);
        assert!(server.await.unwrap().is_some());
    }

    /// The staged provider and some servers answer the 0x07 with the error
    /// on the view socket and send no data-port ack at all.
    #[tokio::test]
    async fn a_select_refused_on_the_view_before_any_ack_is_a_typed_refusal() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();
        let roster = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)];
        tokio::spawn(async move {
            let (mut view, _) = view.accept().await.unwrap();
            let (mut data, _) = data.accept().await.unwrap();
            serve_sign_in(&mut view, &mut data, &roster).await;
            let mut select = vec![0u8; VIEW_SELECT_PACKET_SIZE as usize];
            view.read_exact(&mut select).await.unwrap();
            view.write_all(&view_error_packet(332)).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        });
        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let started = std::time::Instant::now();
        let err = LobbyClient::new("127.0.0.1", data_port, view_port)
            .handshake(&auth, ROSTER_CHAR_ID, 0, KEY3)
            .await
            .expect_err("a refused select must fail");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(LobbyRefusal::of(&err).map(|r| r.code), Some(332));
    }

    #[test]
    fn the_world_list_request_carries_only_the_passwd() {
        let mut wire = lsb_wire(SESSION_HASH);
        let passwd = wire.clone().next_passwd();
        let packet = build_view_passwd_request(VIEW_CMD_WORLD_LIST, &mut wire);
        assert_eq!(packet.len(), WORLD_LIST_REQUEST_SIZE as usize);
        assert_eq!(&packet[8..12], &VIEW_CMD_WORLD_LIST.to_le_bytes());
        assert_eq!(&packet[12..28], &SESSION_HASH);
        assert_eq!(&packet[WORLD_LIST_PASSWD_OFFSET..], &passwd);
    }

    #[test]
    fn the_world_list_reads_the_id_and_name_of_each_world() {
        let mut packet = vec![0u8; WORLD_ENTRIES_OFFSET + 2 * WORLD_ENTRY_SIZE];
        packet[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
        packet[8..12].copy_from_slice(&VIEW_RESP_WORLD_LIST.to_le_bytes());
        packet[WORLD_COUNT_OFFSET..WORLD_ENTRIES_OFFSET].copy_from_slice(&2u32.to_le_bytes());
        for (i, (id, name)) in [(0x20u32, "Nameless"), (0x21, "Kuluutwo")]
            .into_iter()
            .enumerate()
        {
            let at = WORLD_ENTRIES_OFFSET + i * WORLD_ENTRY_SIZE;
            packet[at..at + 4].copy_from_slice(&id.to_le_bytes());
            packet[at + 4..at + 4 + name.len()].copy_from_slice(name.as_bytes());
        }
        let worlds = parse_world_list(&packet).unwrap();
        assert_eq!(
            worlds,
            [
                LobbyWorld {
                    id: 0x20,
                    name: "Nameless".into()
                },
                LobbyWorld {
                    id: 0x21,
                    name: "Kuluutwo".into()
                }
            ]
        );
        packet[WORLD_COUNT_OFFSET] = 9;
        assert!(parse_world_list(&packet).is_err());
    }

    #[test]
    fn transport_failures_map_to_the_reference_numbers() {
        let timed_out: anyhow::Error = LobbyTimedOut {
            step: "x",
            secs: 20,
        }
        .into();
        assert_eq!(lobby_transport_code(&timed_out), Some(113));
        let dropped = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))
            .context("reading 0x05 key reply size");
        assert_eq!(lobby_transport_code(&dropped), Some(101));
        assert_eq!(lobby_transport_code(&anyhow::anyhow!("other")), None);
    }

    pub(super) fn next_login_packet(char_id: u32, name: &str) -> Vec<u8> {
        let mut buf = vec![0u8; NEXT_LOGIN_PACKET_SIZE as usize];
        buf[0..4].copy_from_slice(&NEXT_LOGIN_PACKET_SIZE.to_le_bytes());
        buf[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
        buf[8..12].copy_from_slice(&VIEW_RESP_NEXT_LOGIN.to_le_bytes());
        buf[NEXT_LOGIN_CHAR_ID_OFFSET..NEXT_LOGIN_CHAR_ID_OFFSET + 4]
            .copy_from_slice(&char_id.to_le_bytes());
        let name_bytes = name.as_bytes();
        let n = name_bytes.len().min(NEXT_LOGIN_NAME_LEN - 1);
        buf[NEXT_LOGIN_NAME_OFFSET..NEXT_LOGIN_NAME_OFFSET + n].copy_from_slice(&name_bytes[..n]);
        buf[NEXT_LOGIN_SERVER_IP_OFFSET..NEXT_LOGIN_SERVER_IP_OFFSET + 4]
            .copy_from_slice(&HANDOFF_SERVER_IP.to_le_bytes());
        buf[NEXT_LOGIN_SERVER_PORT_OFFSET..NEXT_LOGIN_SERVER_PORT_OFFSET + 4]
            .copy_from_slice(&(HANDOFF_SERVER_PORT as u32).to_le_bytes());
        buf
    }

    /// The lobby exchange `handshake` drives, down to the 0x07 select it hands
    /// back for inspection. `None` when the client hung up before selecting.
    async fn fake_lobby(
        view: TcpListener,
        data: TcpListener,
        roster: Vec<CharSlot>,
        refuse_with: Option<u16>,
    ) -> Option<Vec<u8>> {
        let (mut view, _) = view.accept().await.ok()?;
        let (mut data, _) = data.accept().await.ok()?;

        serve_sign_in(&mut view, &mut data, &roster).await;

        let mut select = vec![0u8; VIEW_SELECT_PACKET_SIZE as usize];
        view.read_exact(&mut select).await.ok()?;

        data.write_all(&DATA_ACK_SELECT).await.ok()?;
        let mut req_handoff = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut req_handoff).await.ok()?;
        assert_eq!(&req_handoff[1..21], &EXPECTED_MAP_SEED);
        let reply = match refuse_with {
            Some(code) => view_error_packet(code),
            None => next_login_packet(select_char_id(&select), ROSTER_CHAR_NAME),
        };
        view.write_all(&reply).await.ok()?;

        Some(select)
    }

    /// The regression kuluu-3nd2 fixed: `CharSelection::Id` has no name to pass
    /// (session.rs calls `handshake` with the id alone), and LSB closes the
    /// socket when the 0x07's name doesn't match the id
    /// (vendor/server/src/login/view_session.cpp view_session::read_func).
    #[tokio::test]
    async fn handshake_by_id_puts_the_roster_name_on_the_wire() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();

        let roster = vec![
            slot(UNOWNED_CHAR_ID, "Alpha"),
            slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME),
        ];
        let server = tokio::spawn(fake_lobby(view, data, roster, None));

        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let handoff = LobbyClient::new("127.0.0.1", data_port, view_port)
            .handshake(&auth, ROSTER_CHAR_ID, 0, KEY3)
            .await
            .expect("handshake");
        assert_eq!(handoff.char_id, ROSTER_CHAR_ID);
        assert_eq!(handoff.world_name, ROSTER_WORLD);
        assert_eq!(handoff.server_port, HANDOFF_SERVER_PORT);
        assert_eq!(handoff.session_key_seed, EXPECTED_MAP_SEED);

        let select = server
            .await
            .unwrap()
            .expect("the 0x07 select the client sent");
        assert_eq!(select_char_id(&select), ROSTER_CHAR_ID);
        assert_eq!(select_name(&select), ROSTER_CHAR_NAME);
    }

    #[tokio::test]
    async fn handshake_fails_before_the_wire_when_the_account_lacks_the_id() {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let view_port = view.local_addr().unwrap().port();
        let data_port = data.local_addr().unwrap().port();

        let roster = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)];
        let server = tokio::spawn(fake_lobby(view, data, roster, None));

        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        };
        let err = LobbyClient::new("127.0.0.1", data_port, view_port)
            .handshake(&auth, UNOWNED_CHAR_ID, 0, KEY3)
            .await
            .expect_err("an id the account does not own must not reach the 0x07");
        let err = err.to_string();
        assert!(err.contains(&UNOWNED_CHAR_ID.to_string()), "{err}");
        assert!(err.contains(ROSTER_CHAR_NAME), "{err}");
        assert!(
            server.await.unwrap().is_none(),
            "no 0x07 may reach the server for an id the account does not own"
        );
    }

    #[test]
    fn view_select_carries_the_roster_name_where_lsb_reads_it() {
        let chars = [slot(1, "Alpha"), slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)];
        let mut wire = LobbyWire::LandSandBoat {
            session_hash: SESSION_HASH,
            md5_key: 0,
            file_sum: 0,
        };
        let packet = build_view_select_by_id(&chars, ROSTER_CHAR_ID, &mut wire).unwrap();
        assert_eq!(&packet[12..28], &SESSION_HASH);

        assert_eq!(packet.len(), VIEW_SELECT_PACKET_SIZE as usize);
        assert_eq!(select_char_id(&packet), ROSTER_CHAR_ID);
        assert_eq!(select_name(&packet), ROSTER_CHAR_NAME);
    }

    #[test]
    fn an_unknown_id_reports_the_account_roster() {
        let chars = [slot(1, "Alpha"), slot(2, "Bravo")];
        let mut wire = LobbyWire::LandSandBoat {
            session_hash: SESSION_HASH,
            md5_key: 0,
            file_sum: 0,
        };
        let err = build_view_select_by_id(&chars, 9, &mut wire)
            .unwrap_err()
            .to_string();
        assert!(err.contains('9'), "{err}");
        for c in &chars {
            assert!(err.contains(&c.char_id.to_string()), "{err}");
            assert!(err.contains(&c.name), "{err}");
        }
        assert!(build_view_select_by_id(&[], 9, &mut wire).is_err());
    }
}
