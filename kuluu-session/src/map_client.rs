use std::net::SocketAddr;

use anyhow::{anyhow, bail, Context, Result};
use tokio::net::UdpSocket;

use ffxi_proto::{blowfish, framing, md5, zlib};

mod retention;

pub const GP_CLI_LOGIN_SIZE: usize = 92;

pub const BOOTSTRAP_DATAGRAM_SIZE: usize = framing::FFXI_HEADER_SIZE + GP_CLI_LOGIN_SIZE + 16;

/// Sync of the bootstrap subpacket (`ffxi_proto::map::c2s::LOGIN`), and
/// thus the bootstrap datagram header. The server's `client_packet_id`
/// starts at 0 (vendor/server/src/map/map_session.h MapSession client_packet_id) and advances here,
/// so the first post-bootstrap subpacket must use the next sync.
pub const BOOTSTRAP_SUB_SYNC: u16 = 1;

#[derive(Debug, Clone)]
pub struct BootstrapArgs<'a> {
    pub char_id: u32,
    pub char_name: &'a str,
    pub account_name: &'a str,

    pub ticket: [u8; 16],

    pub version: u32,

    pub platform: [u8; 4],

    pub cli_lang: u16,
}

pub struct MapClient {
    socket: std::sync::Arc<UdpSocket>,
    server: SocketAddr,
    blowfish: blowfish::State,
    decompress_table: zlib::DecompressTable,
    compress_table: zlib::CompressTable,

    bytes_sent: std::sync::atomic::AtomicU64,
    bytes_recv: std::sync::atomic::AtomicU64,
    ledger: std::sync::Mutex<DatagramLedger>,
    /// Set by the bootstrap, which opens a connection, and dropped with it. A
    /// socket that never sent one repeats nothing.
    retention: std::sync::Mutex<Option<retention::Retention>>,

    pub seed: [u8; 20],

    /// Set once any datagram of the current connection decodes; stops the
    /// login resend task.
    heard: std::sync::Arc<std::sync::atomic::AtomicBool>,
    login_retry: Option<tokio::task::JoinHandle<()>>,
    /// When the current connection started to wait for its login answer.
    login_wait_from: Option<std::time::Instant>,
}

impl Drop for MapClient {
    fn drop(&mut self) {
        if let Some(task) = self.login_retry.take() {
            task.abort();
        }
    }
}

impl MapClient {
    pub async fn connect(server: SocketAddr, seed: [u8; 20]) -> Result<Self> {
        // FFXI_MAP_LOCAL_PORT pins the local UDP port: under Docker Desktop/WSL2 the s2c return
        // path needs a one-shot DNAT in cow-map's netns (the CowEngine repo's
        // runbook covers it; that repo is not part of this tree),
        // and an ephemeral bind changes its target on every run.
        let local = match std::env::var("FFXI_MAP_LOCAL_PORT") {
            Ok(port) => format!("0.0.0.0:{port}"),
            Err(_) => "0.0.0.0:0".to_string(),
        };
        Self::connect_with_local(server, seed, &local).await
    }

    pub async fn connect_with_local(
        server: SocketAddr,
        seed: [u8; 20],
        local: &str,
    ) -> Result<Self> {
        let socket = UdpSocket::bind(local)
            .await
            .with_context(|| format!("UDP bind {local}"))?;
        tracing::info!(local_addr = %socket.local_addr()?, "UDP socket bound");
        Self::finish(server, seed, socket)
    }

    /// Sync variant of [`Self::connect_with_local`] for offline test fixtures:
    /// binds the same ephemeral UDP socket without a runtime. No datagram is
    /// sent until one is explicitly requested. The std socket is flipped to
    /// non-blocking first: tokio's `from_std` debug-asserts on Unix that the
    /// fd is already non-blocking, and the std bind is blocking.
    pub fn connect_with_local_sync(
        server: SocketAddr,
        seed: [u8; 20],
        local: &str,
    ) -> Result<Self> {
        let std_socket =
            std::net::UdpSocket::bind(local).with_context(|| format!("UDP bind {local}"))?;
        std_socket
            .set_nonblocking(true)
            .with_context(|| "set UDP socket non-blocking")?;
        Self::finish(server, seed, UdpSocket::from_std(std_socket)?)
    }

    fn finish(server: SocketAddr, seed: [u8; 20], socket: UdpSocket) -> Result<Self> {
        let blowfish = derive_blowfish(&seed);
        let decompress_table =
            zlib::DecompressTable::new().map_err(|e| anyhow!("decompress table init: {e}"))?;
        let compress_table =
            zlib::CompressTable::new().map_err(|e| anyhow!("compress table init: {e}"))?;
        Ok(Self {
            socket: std::sync::Arc::new(socket),
            heard: Default::default(),
            login_retry: None,
            login_wait_from: None,
            server,
            blowfish,
            decompress_table,
            compress_table,
            bytes_sent: std::sync::atomic::AtomicU64::new(0),
            bytes_recv: std::sync::atomic::AtomicU64::new(0),
            ledger: Default::default(),
            retention: Default::default(),
            seed,
        })
    }

    /// `last_sub_sync` must be the sync of the LAST subpacket in
    /// `sub_packets_payload`: the server dispatches a subpacket only when its
    /// sync falls in `(client_packet_id, header_u16[0]]` and then advances
    /// `client_packet_id` to the header value — anything outside the window is
    /// skipped with no log (vendor/server/src/map/map_networking.cpp MapNetworking::parse).
    ///
    /// After the bootstrap the datagram also carries, ahead of these
    /// sub-packets, every one the server has not acknowledged, so a caller may
    /// pass an empty payload to repeat them. That is every datagram, not only a
    /// periodic one: a datagram without them would move the server past a lost
    /// packet. An error means that none of `sub_packets_payload` was queued.
    pub async fn send_encrypted(
        &self,
        sub_packets_payload: &[u8],
        last_sub_sync: u16,
        ack_server_seq: u16,
    ) -> Result<()> {
        let outgoing = match self.retention_mut().as_ref() {
            Some(ring) => Some(
                ring.compose(sub_packets_payload, last_sub_sync)
                    .inspect_err(|e| tracing::warn!(error = %e, "c2s packets refused"))?,
            ),
            None => None,
        };
        let (sub_packets_payload, datagram_number) = outgoing
            .as_ref()
            .map_or((sub_packets_payload, last_sub_sync), |outgoing| {
                (outgoing.payload.as_slice(), outgoing.number)
            });
        let (compressed_bits, compressed) = self
            .compress_table
            .compress(sub_packets_payload)
            .map_err(|e| anyhow!("compress: {e}"))?;

        let mut tail = compressed;
        tail.extend_from_slice(&(compressed_bits as u32).to_le_bytes());
        let digest = ffxi_proto::md5::md5(&tail);
        tail.extend_from_slice(&digest);

        let mut frame = vec![0u8; framing::FFXI_HEADER_SIZE + tail.len()];
        frame[0..2].copy_from_slice(&datagram_number.to_le_bytes());
        frame[2..4].copy_from_slice(&ack_server_seq.to_le_bytes());
        frame[4..6].copy_from_slice(&datagram_number.to_le_bytes());

        frame[framing::FFXI_HEADER_SIZE..].copy_from_slice(&tail);

        framing::encrypt_in_place(&mut frame, &self.blowfish);

        let n = self
            .socket
            .send_to(&frame, &self.server)
            .await
            .context("UDP send_to (encrypted)")?;
        if n != frame.len() {
            bail!("partial encrypted UDP send: {n} of {}", frame.len());
        }
        self.bytes_sent
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        self.ledger_mut().sent(datagram_number);
        trace_map_packets("out", sub_packets_payload, datagram_number);
        if let (Some(outgoing), Some(ring)) = (outgoing, self.retention_mut().as_mut()) {
            ring.commit(outgoing);
        }
        Ok(())
    }

    /// Encrypted datagrams sent on this connection that no server datagram
    /// has acknowledged yet.
    pub fn unacked_datagrams(&self) -> usize {
        self.ledger_mut().outstanding()
    }

    /// Sent c2s packets that wait for the server's acknowledgement.
    pub fn retained_packets(&self) -> usize {
        self.retention_mut()
            .as_ref()
            .map_or(0, retention::Retention::len)
    }

    /// Takes a server sequence that restarted below the last accepted one.
    /// `server_id` and `ack` are the header of the datagram that proved it.
    pub fn restart_server_sequence(&self, server_id: u16, ack: u16) {
        let mut ledger = self.ledger_mut();
        ledger.server_id = None;
        ledger.server_datagram(server_id, ack);
        if let Some(ring) = self.retention_mut().as_mut() {
            ring.restart_server_sequence();
            ring.server_datagram(server_id, ack);
        }
    }

    fn retention_mut(&self) -> std::sync::MutexGuard<'_, Option<retention::Retention>> {
        self.retention
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn ledger_mut(&self) -> std::sync::MutexGuard<'_, DatagramLedger> {
        self.ledger
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub async fn send_bootstrap(&self, args: &BootstrapArgs<'_>) -> Result<()> {
        let datagram = build_bootstrap_packet(args, 0)?;
        debug_assert_eq!(datagram.len(), BOOTSTRAP_DATAGRAM_SIZE);
        let n = self
            .socket
            .send_to(&datagram, &self.server)
            .await
            .context("UDP send_to")?;
        if n != datagram.len() {
            bail!("partial UDP send: {n} of {}", datagram.len());
        }
        self.bytes_sent
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        *self.retention_mut() = Some(Default::default());
        Ok(())
    }

    /// True once a datagram from the current map server has decoded.
    pub fn login_answered(&self) -> bool {
        self.heard.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Time since the current connection sent its login; zero before one.
    pub fn login_wait(&self) -> std::time::Duration {
        self.login_wait_from
            .map_or(std::time::Duration::ZERO, |from| from.elapsed())
    }

    /// Resend the login datagram with the retry word at 1 every `period`, at
    /// most `resends` times, and stop at the first datagram that decodes.
    ///
    /// The server drops every packet but the login from an address it has no
    /// session for, so a login that reaches the map server before its pending
    /// session exists is recovered only by this resend. The reference sends
    /// the login once with the retry word at 0, then resends it with the word
    /// at 1 about every 2 s, 60 times, at login and at a zone change
    /// (reference observation, `docs/map-login-retry-observation-20261215.json`).
    /// [`Self::retarget`] clears the answered state, so each connection
    /// resends until its own server answers.
    pub fn start_login_retry(
        &mut self,
        args: &BootstrapArgs<'_>,
        period: std::time::Duration,
        resends: u32,
    ) -> Result<()> {
        let datagram = build_bootstrap_packet(args, 1)?;
        let socket = self.socket.clone();
        let heard = self.heard.clone();
        let server = self.server;
        self.login_wait_from = Some(std::time::Instant::now());
        if let Some(old) = self.login_retry.take() {
            old.abort();
        }
        self.login_retry = Some(tokio::spawn(async move {
            for _ in 0..resends {
                tokio::time::sleep(period).await;
                if heard.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                match socket.send_to(&datagram, server).await {
                    Ok(_) => tracing::info!("resent login 0x00A (retry 1)"),
                    Err(e) => tracing::warn!(error = %e, "login 0x00A resend failed"),
                }
            }
        }));
        Ok(())
    }

    pub async fn recv_decrypted(&self) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; ffxi_proto::map::MAX_DATAGRAM];
        let (n, src) = self
            .socket
            .recv_from(&mut buf)
            .await
            .context("UDP recv_from")?;
        buf.truncate(n);
        self.bytes_recv
            .fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        let out = self.decode_datagram(buf, src)?;
        self.heard.store(true, std::sync::atomic::Ordering::Relaxed);
        let header = framing::Header::read(&out[..framing::FFXI_HEADER_SIZE]);
        self.ledger_mut()
            .server_datagram(header.id_and_size, header.sync_in);
        if let Some(ring) = self.retention_mut().as_mut() {
            ring.server_datagram(header.id_and_size, header.sync_in);
        }
        Ok(out)
    }

    /// Decrypt, verify and inflate one datagram; both directions share the
    /// framing, so a fixture holding the same seed can read client datagrams.
    pub(crate) fn decode_datagram(&self, mut buf: Vec<u8>, src: SocketAddr) -> Result<Vec<u8>> {
        let n = buf.len();
        if n < framing::MIN_FRAME_SIZE {
            bail!("undersized response datagram: {n} bytes");
        }

        framing::decrypt_in_place(&mut buf, &self.blowfish);

        if n < framing::FFXI_HEADER_SIZE + 20 {
            bail!("response too short to hold size+md5 trailer: {n}");
        }
        let size_off = n - 4 - 16;

        let compressed_bits =
            u32::from_le_bytes(buf[size_off..size_off + 4].try_into().unwrap()) as usize;
        let compressed_bytes = compressed_bits.div_ceil(8);
        let compressed_end = framing::FFXI_HEADER_SIZE + compressed_bytes;
        if compressed_end > size_off {
            bail!(
                "compressed payload {compressed_bytes} bytes ({compressed_bits} bits) overruns size field at {size_off}"
            );
        }

        let body_range = framing::FFXI_HEADER_SIZE..(n - 16);
        let trailer: [u8; 16] = buf[n - 16..n].try_into().unwrap();
        let computed = md5::md5(&buf[body_range.clone()]);
        if computed != trailer {
            bail!(
                "MD5 trailer mismatch — got {} expected {}",
                hex16(&computed),
                hex16(&trailer)
            );
        }
        let payload_bits = compressed_bits.saturating_sub(8);
        let decompressed = self
            .decompress_table
            .decompress(
                &buf[framing::FFXI_HEADER_SIZE..compressed_end],
                payload_bits,
            )
            .map_err(|e| anyhow!("decompress: {e}"))?;
        let mut out = Vec::with_capacity(framing::FFXI_HEADER_SIZE + decompressed.len());
        out.extend_from_slice(&buf[..framing::FFXI_HEADER_SIZE]);
        out.extend_from_slice(&decompressed);

        let opcodes: Vec<String> = framing::walk_sub_packets(&decompressed)
            .filter_map(|r| r.ok().map(|s| format!("0x{:03x}", s.opcode)))
            .collect();
        if !opcodes.is_empty() {
            // `stamp` is the server's server_packet_id as stamped on this
            // datagram (preparePacket, vendor/server/src/map/map_networking.cpp):
            // our next c2s must ack exactly this value or parse()'s retransmit
            // guard eats it. Watching stamp vs. the ack we send next is how a
            // desync shows up in the log.
            let stamp = u16::from_le_bytes(buf[0..2].try_into().unwrap());
            tracing::info!(
                bytes = n,
                src = %src,
                stamp,
                sub_count = opcodes.len(),
                sub_opcodes = opcodes.join(" "),
                "recv"
            );
        }

        trace_map_packets(
            "in",
            &decompressed,
            u16::from_le_bytes(buf[0..2].try_into().unwrap()),
        );
        Ok(out)
    }

    pub fn server_addr(&self) -> SocketAddr {
        self.server
    }

    pub fn traffic_totals(&self) -> (u64, u64) {
        use std::sync::atomic::Ordering;
        (
            self.bytes_sent.load(Ordering::Relaxed),
            self.bytes_recv.load(Ordering::Relaxed),
        )
    }

    pub fn retarget(&mut self, new_server: SocketAddr, new_seed: [u8; 20]) {
        if let Some(task) = self.login_retry.take() {
            task.abort();
        }
        // A late datagram from the old zone fails to decode under the new key,
        // so only the new server's answer sets this again.
        self.heard
            .store(false, std::sync::atomic::Ordering::Relaxed);
        // The new server numbers datagrams afresh and never acknowledges an id of the old one.
        *self.ledger_mut() = DatagramLedger::default();
        *self.retention_mut() = None;
        self.server = new_server;
        self.seed = new_seed;
        self.blowfish = derive_blowfish(&new_seed);
    }
}

fn parse_npc_trace_actor(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse::<u32>().ok().filter(|id| *id != 0)
}

// Ten decimal digits and one optional newline contain any u32 actor ID.
const MAX_NPC_TRACE_SELECTOR_BYTES: u64 = 11;

fn read_npc_trace_selector(path: &std::path::Path) -> Option<u32> {
    use std::io::Read;
    if !path.is_absolute() {
        return None;
    }
    let before = std::fs::symlink_metadata(path).ok()?;
    if !before.is_file() || before.len() > MAX_NPC_TRACE_SELECTOR_BYTES {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let opened = file.metadata().ok()?;
    if !opened.is_file() || opened.len() != before.len() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != opened.dev() || before.ino() != opened.ino() {
            return None;
        }
    }
    let mut bytes = Vec::with_capacity(MAX_NPC_TRACE_SELECTOR_BYTES as usize + 1);
    file.take(MAX_NPC_TRACE_SELECTOR_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_NPC_TRACE_SELECTOR_BYTES {
        return None;
    }
    let value = std::str::from_utf8(&bytes).ok()?;
    parse_npc_trace_actor(value.strip_suffix('\n').unwrap_or(value))
}

fn selected_npc_trace_actor(
    fixed: Option<&std::ffi::OsStr>,
    selector: Option<&std::ffi::OsStr>,
) -> Option<u32> {
    match (fixed, selector) {
        (Some(value), None) => parse_npc_trace_actor(value.to_str()?),
        (None, Some(path)) => read_npc_trace_selector(std::path::Path::new(path)),
        _ => None,
    }
}

fn trace_owned_npc_packet(direction: &str, opcode: u16, body: &[u8], actor: Option<u32>) -> bool {
    let Some(actor) = actor else { return false };
    direction == "in"
        && opcode == 0x00E
        && body
            .get(..4)
            .is_some_and(|bytes| bytes == actor.to_le_bytes())
}

/// Inbound ids that carry login or chat payloads; `KULUU_TRACE_IN_IDS` ignores them.
const UNTRACEABLE_INBOUND_IDS: [u16; 5] = [0x009, 0x00A, 0x00B, 0x017, 0x0B5];

/// Outbound ids that carry login, logout, chat, or tell payloads; `KULUU_TRACE_OUT_IDS` ignores them.
const UNTRACEABLE_OUTBOUND_IDS: [u16; 4] = [0x00A, 0x00B, 0x0B5, 0x0B6];

fn parse_trace_in_ids(value: Option<&std::ffi::OsStr>) -> Vec<u16> {
    parse_trace_ids(value, &UNTRACEABLE_INBOUND_IDS)
}

fn parse_trace_out_ids(value: Option<&std::ffi::OsStr>) -> Vec<u16> {
    parse_trace_ids(value, &UNTRACEABLE_OUTBOUND_IDS)
}

/// Parse a comma list of hex subpacket ids such as `0x00D,0x037`.
/// Malformed entries, ids above `0x1FF`, and `refused` ids select nothing.
fn parse_trace_ids(value: Option<&std::ffi::OsStr>, refused: &[u16]) -> Vec<u16> {
    let Some(value) = value.and_then(|value| value.to_str()) else {
        return Vec::new();
    };
    value
        .split(',')
        .filter_map(|entry| {
            let entry = entry.trim();
            let digits = entry
                .strip_prefix("0x")
                .or_else(|| entry.strip_prefix("0X"))
                .unwrap_or(entry);
            u16::from_str_radix(digits, 16).ok()
        })
        .filter(|id| *id <= 0x1FF && !refused.contains(id))
        .collect()
}

// Trace movement, action, and explicitly selected NPC or id packets without login or chat payloads.
// Outbound receipts follow the completed datagram write.
fn trace_map_packets(direction: &str, payload: &[u8], datagram_sequence: u16) {
    if !tracing::enabled!(target: "map_packet", tracing::Level::TRACE) {
        return;
    }
    let actor = selected_npc_trace_actor(
        std::env::var_os("KULUU_TRACE_NPC_ACTOR").as_deref(),
        std::env::var_os("KULUU_TRACE_NPC_ACTOR_FILE").as_deref(),
    );
    let in_ids = parse_trace_in_ids(std::env::var_os("KULUU_TRACE_IN_IDS").as_deref());
    let out_ids = parse_trace_out_ids(std::env::var_os("KULUU_TRACE_OUT_IDS").as_deref());
    let mut offset = 0;
    for packet in framing::walk_sub_packets(payload) {
        let Ok(packet) = packet else { break };
        let end = offset + framing::SUBPACKET_HEADER_SIZE + packet.data.len();
        if matches!(
            (direction, packet.opcode),
            ("out", 0x015 | 0x01A) | ("in", 0x037)
        ) || trace_owned_npc_packet(direction, packet.opcode, packet.data, actor)
            || (direction == "in" && in_ids.contains(&packet.opcode))
            || (direction == "out" && out_ids.contains(&packet.opcode))
        {
            tracing::trace!(
                target: "map_packet",
                direction,
                datagram_sequence,
                opcode = packet.opcode,
                sequence = packet.sequence,
                bytes = %hex::encode(&payload[offset..end]),
                "map subpacket"
            );
        }
        offset = end;
    }
}

pub fn rotate_session_key_seed(seed: &mut [u8; 20]) {
    let cur = u32::from_le_bytes(seed[16..20].try_into().unwrap());
    let next = cur.wrapping_add(2);
    seed[16..20].copy_from_slice(&next.to_le_bytes());
}

fn derive_blowfish(seed: &[u8; 20]) -> blowfish::State {
    let mut hash = md5::md5(seed);
    if let Some(zero_at) = hash.iter().position(|&b| b == 0) {
        for b in &mut hash[zero_at..] {
            *b = 0;
        }
    }
    blowfish::State::new(&hash)
}

/// `retry` is the GP_CLI_LOGIN `unknown00` word (body offset 6), which the
/// client raises on every resend.
fn build_bootstrap_packet(args: &BootstrapArgs<'_>, retry: u16) -> Result<Vec<u8>> {
    let mut frame = vec![0u8; BOOTSTRAP_DATAGRAM_SIZE];

    frame[0..2].copy_from_slice(&BOOTSTRAP_SUB_SYNC.to_le_bytes());
    frame[4..6].copy_from_slice(&BOOTSTRAP_SUB_SYNC.to_le_bytes());

    let body = &mut frame[framing::FFXI_HEADER_SIZE..framing::FFXI_HEADER_SIZE + GP_CLI_LOGIN_SIZE];

    let size_words = framing::subpacket_size_words(GP_CLI_LOGIN_SIZE);
    let header_word = framing::subpacket_header_word(ffxi_proto::map::c2s::LOGIN, size_words);
    body[0..2].copy_from_slice(&header_word.to_le_bytes());

    body[2..4].copy_from_slice(&BOOTSTRAP_SUB_SYNC.to_le_bytes());

    body[6..8].copy_from_slice(&retry.to_le_bytes());
    body[12..16].copy_from_slice(&args.char_id.to_le_bytes());

    write_fixed(&mut body[34..49], args.char_name.as_bytes());

    write_fixed(&mut body[49..64], args.account_name.as_bytes());

    body[64..80].copy_from_slice(&args.ticket);

    body[80..84].copy_from_slice(&args.version.to_le_bytes());

    body[84..88].copy_from_slice(&args.platform);

    body[88..90].copy_from_slice(&args.cli_lang.to_le_bytes());

    let sum: u32 = body[8..GP_CLI_LOGIN_SIZE].iter().map(|&b| b as u32).sum();
    body[4] = sum as u8;

    let payload_range = framing::FFXI_HEADER_SIZE..(framing::FFXI_HEADER_SIZE + GP_CLI_LOGIN_SIZE);
    let digest = md5::md5(&frame[payload_range]);
    frame[BOOTSTRAP_DATAGRAM_SIZE - 16..].copy_from_slice(&digest);

    Ok(frame)
}

fn write_fixed(dst: &mut [u8], src: &[u8]) {
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
}

fn hex16(b: &[u8; 16]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[allow(dead_code)]
fn _unused() -> Result<()> {
    Err(anyhow!("compiler-quietener"))
}

/// Ids of sent client datagrams that the server has not acknowledged. Bytes
/// 2-3 of a server header carry the id of the newest client datagram the
/// server has taken. The reference reads them only from a server datagram newer
/// than the last one it accepted. A repeat can carry a newer id, and counting
/// it would shorten the send interval while the server is still behind.
#[derive(Debug, Default)]
struct DatagramLedger {
    unacked: std::collections::VecDeque<u16>,
    /// The number of the last accepted server datagram.
    server_id: Option<u16>,
}

impl DatagramLedger {
    /// Bounds the ledger when the server stops answering.
    const LIMIT: usize = 256;

    fn sent(&mut self, id: u16) {
        if self.unacked.len() == Self::LIMIT {
            self.unacked.pop_front();
        }
        self.unacked.push_back(id);
    }

    /// Takes the acknowledgement of a server datagram, unless it repeats or
    /// precedes the last accepted one.
    fn server_datagram(&mut self, id: u16, ack: u16) {
        let newer = self
            .server_id
            .is_none_or(|last| (id.wrapping_sub(last) as i16) > 0);
        if newer {
            self.server_id = Some(id);
            self.acked(ack);
        }
    }

    fn acked(&mut self, ack: u16) {
        while let Some(&id) = self.unacked.front() {
            if (ack.wrapping_sub(id) as i16) < 0 {
                break;
            }
            self.unacked.pop_front();
        }
    }

    fn outstanding(&self) -> usize {
        self.unacked.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datagram_ledger_counts_sends_newer_than_the_server_ack() {
        let mut ledger = DatagramLedger::default();
        for id in [10, 12, 13] {
            ledger.sent(id);
        }
        ledger.acked(9);
        assert_eq!(ledger.outstanding(), 3);
        ledger.acked(12);
        assert_eq!(ledger.outstanding(), 1);
        ledger.acked(10);
        assert_eq!(ledger.outstanding(), 1);
        ledger.acked(13);
        assert_eq!(ledger.outstanding(), 0);
    }

    #[test]
    fn a_repeated_server_datagram_acknowledges_nothing() {
        let mut ledger = DatagramLedger::default();
        for id in [10, 11, 12] {
            ledger.sent(id);
        }
        ledger.server_datagram(0xFFFF, 10);
        assert_eq!(ledger.outstanding(), 2);
        ledger.server_datagram(0xFFFF, 12);
        ledger.server_datagram(0xFFFE, 12);
        assert_eq!(ledger.outstanding(), 2);
        ledger.server_datagram(0, 12);
        assert_eq!(ledger.outstanding(), 0);
    }

    #[test]
    fn datagram_ledger_handles_id_wrap() {
        let mut ledger = DatagramLedger::default();
        for id in [0xFFFE, 0xFFFF, 0, 1] {
            ledger.sent(id);
        }
        ledger.acked(0);
        assert_eq!(ledger.outstanding(), 1);
    }

    #[test]
    fn npc_trace_filter_requires_valid_owned_incoming_packet() {
        assert_eq!(parse_npc_trace_actor("17639427"), Some(17639427));
        for value in ["", "0", "-1", "0x10", " 1", "4294967296"] {
            assert_eq!(parse_npc_trace_actor(value), None);
        }
        let actor = 17639427u32;
        let body = actor.to_le_bytes();
        assert!(trace_owned_npc_packet("in", 0x00E, &body, Some(actor)));
        assert!(!trace_owned_npc_packet("in", 0x00E, &body, None));
        assert!(!trace_owned_npc_packet(
            "in",
            0x00E,
            &body[..3],
            Some(actor)
        ));
        assert!(!trace_owned_npc_packet("in", 0x00E, &body, Some(actor + 1)));
        assert!(!trace_owned_npc_packet("in", 0x037, &body, Some(actor)));
        assert!(!trace_owned_npc_packet("out", 0x00E, &body, Some(actor)));
    }

    #[test]
    fn npc_trace_selector_is_bounded_and_conflicting_configuration_selects_nothing() {
        use std::ffi::OsStr;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("owned-actor");
        let actor = "17639427";
        let select = || selected_npc_trace_actor(None, Some(path.as_os_str()));
        assert_eq!(select(), None);
        assert_eq!(selected_npc_trace_actor(None, None), None);
        assert_eq!(
            selected_npc_trace_actor(Some(OsStr::new(actor)), None),
            Some(17639427)
        );
        assert_eq!(
            selected_npc_trace_actor(Some(OsStr::new("bad")), None),
            None
        );
        std::fs::write(&path, format!("{actor}\n")).unwrap();
        assert_eq!(select(), Some(17639427));
        assert_eq!(
            selected_npc_trace_actor(Some(OsStr::new(actor)), Some(path.as_os_str())),
            None
        );
        assert_eq!(
            selected_npc_trace_actor(Some(OsStr::new("bad")), Some(path.as_os_str())),
            None
        );
        for value in [
            "",
            "0",
            "-1",
            " 1",
            "1 ",
            "1\n\n",
            "4294967296",
            "123456789012",
        ] {
            std::fs::write(&path, value).unwrap();
            assert_eq!(select(), None, "{value:?}");
        }
        assert_eq!(read_npc_trace_selector(directory.path()), None);
        assert_eq!(
            read_npc_trace_selector(std::path::Path::new("relative")),
            None
        );
    }

    #[test]
    fn npc_trace_selector_follows_atomic_replacement_without_retaining_the_old_actor() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("owned-actor");
        let pending = directory.path().join("next-actor");
        std::fs::write(&path, "17639427").unwrap();
        assert_eq!(read_npc_trace_selector(&path), Some(17639427));
        std::fs::write(&pending, "17639428").unwrap();
        std::fs::rename(&pending, &path).unwrap();
        assert_eq!(read_npc_trace_selector(&path), Some(17639428));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read_npc_trace_selector(&path), None);
    }

    #[cfg(unix)]
    #[test]
    fn npc_trace_selector_rejects_symlinks() {
        let directory = tempfile::tempdir().unwrap();
        let real = directory.path().join("actor");
        let link = directory.path().join("link");
        std::fs::write(&real, "17639427").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(read_npc_trace_selector(&link), None);
    }

    #[test]
    fn rotate_session_key_seed_increments_last_u32_by_two() {
        let mut seed = [0u8; 20];
        seed[16] = 0x00;
        seed[17] = 0x01;
        seed[18] = 0x02;
        seed[19] = 0x03;
        rotate_session_key_seed(&mut seed);

        assert_eq!(&seed[16..20], &[0x02, 0x01, 0x02, 0x03]);

        assert!(seed[..16].iter().all(|&b| b == 0));
    }

    #[test]
    fn rotate_session_key_seed_wraps_at_u32_max() {
        let mut seed = [0u8; 20];
        seed[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        rotate_session_key_seed(&mut seed);

        assert_eq!(&seed[16..20], &1u32.to_le_bytes());
    }

    #[tokio::test]
    async fn packet_trace_records_written_gameplay_without_login_payloads() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let captured = Arc::new(Mutex::new(Vec::new()));
        let writer = Sink(Arc::clone(&captured));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .without_time()
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client =
            MapClient::connect_with_local(server.local_addr().unwrap(), [1; 20], "127.0.0.1:0")
                .await
                .unwrap();
        let mut payload = Vec::new();
        let mut packets = Vec::new();
        for (opcode, value) in [
            (0x00A, 0x11111111u32),
            (0x015, 0x22222222),
            (0x01A, 0x33333333),
            (0x037, 0x44444444),
        ] {
            let mut packet = Vec::new();
            packet.extend_from_slice(
                &framing::subpacket_header_word(opcode, framing::subpacket_size_words(8))
                    .to_le_bytes(),
            );
            packet.extend_from_slice(&(packets.len() as u16 + 1).to_le_bytes());
            packet.extend_from_slice(&value.to_le_bytes());
            payload.extend_from_slice(&packet);
            packets.push(packet);
        }
        client.send_encrypted(&payload, 4, 0).await.unwrap();
        let mut datagram = vec![0; 2048];
        let (count, source) = server.recv_from(&mut datagram).await.unwrap();
        datagram.truncate(count);
        let outbound = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
        assert!(outbound.contains(&hex::encode(&packets[1])));
        assert!(outbound.contains(&hex::encode(&packets[2])));
        assert!(!outbound.contains(&hex::encode(&packets[0])));
        assert!(!outbound.contains(&hex::encode(&packets[3])));
        captured.lock().unwrap().clear();
        let decoded = client.decode_datagram(datagram, source).unwrap();
        assert_eq!(&decoded[framing::FFXI_HEADER_SIZE..], payload);
        let inbound = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
        assert!(inbound.contains(&hex::encode(&packets[3])));
        for packet in &packets[..3] {
            assert!(!inbound.contains(&hex::encode(packet)));
        }
        captured.lock().unwrap().clear();
        let mut oversized = packets[1].clone();
        oversized.extend((0..=255).cycle().take(131_072));
        assert!(client.send_encrypted(&oversized, 5, 0).await.is_err());
        assert!(captured.lock().unwrap().is_empty());
    }

    #[test]
    fn trace_in_ids_parse_hex_and_refuse_login_and_chat() {
        use std::ffi::OsStr;
        assert_eq!(parse_trace_in_ids(None), Vec::<u16>::new());
        assert_eq!(
            parse_trace_in_ids(Some(OsStr::new("0x00D, 37,bad"))),
            vec![0x00D, 0x037]
        );
        assert!(
            parse_trace_in_ids(Some(OsStr::new("0x00A,0x017,0x009,0x00B,0x0B5,0x200"))).is_empty()
        );
    }

    #[tokio::test]
    async fn packet_trace_selected_inbound_ids_only_when_selected() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let captured = Arc::new(Mutex::new(Vec::new()));
        let writer = Sink(Arc::clone(&captured));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .without_time()
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let mut payload = Vec::new();
        let mut packets = Vec::new();
        for (opcode, value) in [(0x00Du16, 0x55555555u32), (0x017, 0x66666666)] {
            let mut packet = Vec::new();
            packet.extend_from_slice(
                &framing::subpacket_header_word(opcode, framing::subpacket_size_words(8))
                    .to_le_bytes(),
            );
            packet.extend_from_slice(&(packets.len() as u16 + 1).to_le_bytes());
            packet.extend_from_slice(&value.to_le_bytes());
            payload.extend_from_slice(&packet);
            packets.push(packet);
        }
        // Env access is confined to this test; no other test reads KULUU_TRACE_IN_IDS.
        std::env::remove_var("KULUU_TRACE_IN_IDS");
        trace_map_packets("in", &payload, 1);
        assert!(captured.lock().unwrap().is_empty());
        std::env::set_var("KULUU_TRACE_IN_IDS", "0x00D,0x017");
        trace_map_packets("in", &payload, 2);
        trace_map_packets("out", &payload, 3);
        std::env::remove_var("KULUU_TRACE_IN_IDS");
        let traced = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
        assert!(traced.contains(&hex::encode(&packets[0])));
        assert!(!traced.contains(&hex::encode(&packets[1])));
        assert_eq!(traced.matches("map subpacket").count(), 1);
    }

    #[test]
    fn trace_out_ids_parse_hex_and_refuse_login_and_chat() {
        use std::ffi::OsStr;
        assert_eq!(parse_trace_out_ids(None), Vec::<u16>::new());
        assert_eq!(
            parse_trace_out_ids(Some(OsStr::new("0x0DD, 193,bad"))),
            vec![0x0DD, 0x193]
        );
        assert!(parse_trace_out_ids(Some(OsStr::new("0x00A,0x00B,0x0B5,0x0B6,0x200"))).is_empty());
    }

    #[tokio::test]
    async fn packet_trace_selected_outbound_ids_only_when_selected() {
        use std::io::Write;
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let captured = Arc::new(Mutex::new(Vec::new()));
        let writer = Sink(Arc::clone(&captured));
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .without_time()
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let mut payload = Vec::new();
        let mut packets = Vec::new();
        for (opcode, value) in [(0x0DDu16, 0x55555555u32), (0x0B5, 0x66666666)] {
            let mut packet = Vec::new();
            packet.extend_from_slice(
                &framing::subpacket_header_word(opcode, framing::subpacket_size_words(8))
                    .to_le_bytes(),
            );
            packet.extend_from_slice(&(packets.len() as u16 + 1).to_le_bytes());
            packet.extend_from_slice(&value.to_le_bytes());
            payload.extend_from_slice(&packet);
            packets.push(packet);
        }
        // Env access is confined to this test; no other test reads KULUU_TRACE_OUT_IDS.
        std::env::remove_var("KULUU_TRACE_OUT_IDS");
        trace_map_packets("out", &payload, 1);
        assert!(captured.lock().unwrap().is_empty());
        std::env::set_var("KULUU_TRACE_OUT_IDS", "0x0DD,0x0B5");
        trace_map_packets("out", &payload, 2);
        trace_map_packets("in", &payload, 3);
        std::env::remove_var("KULUU_TRACE_OUT_IDS");
        let traced = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
        assert!(traced.contains(&hex::encode(&packets[0])));
        assert!(!traced.contains(&hex::encode(&packets[1])));
        assert_eq!(traced.matches("map subpacket").count(), 1);
    }

    #[tokio::test]
    async fn a_zone_change_forgets_the_old_servers_unacknowledged_datagrams() {
        let server = "127.0.0.1:9".parse().unwrap();
        let mut client = MapClient::connect_with_local(server, [0; 20], "127.0.0.1:0")
            .await
            .unwrap();
        client.ledger_mut().sent(1536);
        client.retarget(server, [1; 20]);
        client.ledger_mut().sent(7);
        client.ledger_mut().acked(7);
        assert_eq!(client.unacked_datagrams(), 0);
    }

    /// The map server side of a loopback pair: it reads the client's
    /// datagrams and sends headers that acknowledge them.
    async fn loopback_server(seed: [u8; 20]) -> (UdpSocket, MapClient, MapClient) {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client =
            MapClient::connect_with_local(server.local_addr().unwrap(), seed, "127.0.0.1:0")
                .await
                .unwrap();
        let peer =
            MapClient::connect_with_local(client.socket.local_addr().unwrap(), seed, "127.0.0.1:0")
                .await
                .unwrap();
        (server, client, peer)
    }

    async fn received_packets(server: &UdpSocket, reader: &MapClient) -> Vec<u8> {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let (count, source) = server.recv_from(&mut bytes).await.unwrap();
        bytes.truncate(count);
        reader.decode_datagram(bytes, source).unwrap()[framing::FFXI_HEADER_SIZE..].to_vec()
    }

    fn action_packet(number: u16) -> Vec<u8> {
        let mut packet = framing::subpacket_header_word(
            ffxi_proto::map::c2s::ACTION,
            framing::subpacket_size_words(8),
        )
        .to_le_bytes()
        .to_vec();
        packet.extend(number.to_le_bytes());
        packet.extend(u32::from(number).to_le_bytes());
        packet
    }

    #[tokio::test]
    async fn a_sent_packet_repeats_until_a_server_header_acknowledges_it() {
        let (server, client, peer) = loopback_server([8; 20]).await;
        client.send_bootstrap(&fixture_args()).await.unwrap();
        let mut login = vec![0; BOOTSTRAP_DATAGRAM_SIZE];
        server.recv_from(&mut login).await.unwrap();

        let packet = action_packet(2);
        client.send_encrypted(&packet, 2, 0).await.unwrap();
        assert_eq!(received_packets(&server, &peer).await, packet);
        client.send_encrypted(&[], 3, 0).await.unwrap();
        assert_eq!(received_packets(&server, &peer).await, packet);

        peer.send_encrypted(&[], 1, 2).await.unwrap();
        client.recv_decrypted().await.unwrap();
        assert_eq!(client.retained_packets(), 0);
        let next = action_packet(4);
        client.send_encrypted(&next, 4, 1).await.unwrap();
        assert_eq!(received_packets(&server, &peer).await, next);
    }

    #[tokio::test]
    async fn a_new_connection_starts_with_nothing_to_repeat() {
        let (server, mut client, peer) = loopback_server([9; 20]).await;
        client.send_bootstrap(&fixture_args()).await.unwrap();
        client
            .send_encrypted(&action_packet(2), 2, 0)
            .await
            .unwrap();
        assert_eq!(client.retained_packets(), 1);
        client.retarget(server.local_addr().unwrap(), [9; 20]);
        assert_eq!(client.retained_packets(), 0);
        client.send_bootstrap(&fixture_args()).await.unwrap();
        assert_eq!(client.retained_packets(), 0);

        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        for _ in 0..3 {
            server.recv_from(&mut bytes).await.unwrap();
        }
        let next = action_packet(2);
        client.send_encrypted(&next, 2, 0).await.unwrap();
        assert_eq!(received_packets(&server, &peer).await, next);
    }

    /// Use an ephemeral port so concurrent tests cannot collide with a configured DNAT pin.
    #[tokio::test]
    async fn retarget_preserves_local_socket_port() {
        let server_a: SocketAddr = "127.0.0.1:1".parse().unwrap();
        let server_b: SocketAddr = "127.0.0.2:2".parse().unwrap();
        let seed_a = [1u8; 20];
        let seed_b = [2u8; 20];
        let mut client = MapClient::connect_with_local(server_a, seed_a, "0.0.0.0:0")
            .await
            .unwrap();
        let local_before = client.socket.local_addr().unwrap();
        client.retarget(server_b, seed_b);
        let local_after = client.socket.local_addr().unwrap();
        assert_eq!(
            local_before, local_after,
            "retarget must keep the same local (ip, port)"
        );
        assert_eq!(client.server, server_b, "retarget updates server");
        assert_eq!(client.seed, seed_b, "retarget updates seed");
    }

    fn fixture_args() -> BootstrapArgs<'static> {
        BootstrapArgs {
            char_id: 7,
            char_name: "Retry",
            account_name: "retry",
            ticket: [0; 16],
            version: 0,
            platform: *b"WIN\0",
            cli_lang: 0,
        }
    }

    #[test]
    fn retry_datagram_differs_only_in_retry_word_and_digest() {
        let first = build_bootstrap_packet(&fixture_args(), 0).unwrap();
        let again = build_bootstrap_packet(&fixture_args(), 1).unwrap();
        let word = framing::FFXI_HEADER_SIZE + 6;
        assert_eq!(&first[word..word + 2], &[0, 0]);
        assert_eq!(&again[word..word + 2], &[1, 0]);
        assert_eq!(first[..word], again[..word]);
    }

    /// The fake server ignores the first two resends and answers the third.
    /// The client must resend with retry 1 until the answer decodes, then stop.
    #[tokio::test]
    async fn login_retry_resends_until_answered_then_stops() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let seed = [3u8; 20];
        let mut client =
            MapClient::connect_with_local(server.local_addr().unwrap(), seed, "0.0.0.0:0")
                .await
                .unwrap();
        let period = std::time::Duration::from_millis(40);
        client
            .start_login_retry(&fixture_args(), period, 60)
            .unwrap();
        let word = framing::FFXI_HEADER_SIZE + 6;
        let mut buf = vec![0u8; 2048];
        let mut from = None;
        let started = std::time::Instant::now();
        for _ in 0..3 {
            let (n, src) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!(n, BOOTSTRAP_DATAGRAM_SIZE);
            assert_eq!(&buf[word..word + 2], &[1, 0], "retry word");
            from = Some(src);
        }
        assert!(started.elapsed() >= period * 2, "spacing");
        let peer = MapClient::connect_with_local(from.unwrap(), seed, "0.0.0.0:0")
            .await
            .unwrap();
        peer.send_encrypted(&[], 1, 0).await.unwrap();
        assert!(!client.login_answered());
        assert!(
            client.login_wait() >= period * 2,
            "the wait runs from the send"
        );
        client.recv_decrypted().await.unwrap();
        assert!(client.login_answered());
        // Drain anything already in flight, then expect silence.
        tokio::time::sleep(period * 2).await;
        while server.try_recv_from(&mut buf).is_ok() {}
        let quiet = tokio::time::timeout(period * 4, server.recv_from(&mut buf)).await;
        assert!(quiet.is_err(), "no resend after the first reply");
    }

    #[tokio::test]
    async fn login_retry_stops_after_its_resend_count() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut client =
            MapClient::connect_with_local(server.local_addr().unwrap(), [4u8; 20], "0.0.0.0:0")
                .await
                .unwrap();
        let period = std::time::Duration::from_millis(30);
        client
            .start_login_retry(&fixture_args(), period, 5)
            .unwrap();
        tokio::time::timeout(period * 40, client.login_retry.as_mut().unwrap())
            .await
            .expect("the resend task ends after its count")
            .unwrap();
        // try_recv_from reads tokio's cached readiness, which can miss the
        // last datagram under load; recv_from waits for the reactor instead.
        let mut buf = vec![0u8; 2048];
        let mut count = 0;
        while matches!(
            tokio::time::timeout(period * 4, server.recv_from(&mut buf)).await,
            Ok(Ok(_))
        ) {
            count += 1;
        }
        assert_eq!(count, 5, "one datagram per resend");
        assert!(!client.login_answered());
    }

    /// A zone change keeps the socket, and the old server has answered on it.
    /// The new connection must still resend its login until the new server answers.
    #[tokio::test]
    async fn login_retry_resends_again_after_a_zone_change() {
        let old_server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let new_server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let old_seed = [5u8; 20];
        let mut client =
            MapClient::connect_with_local(old_server.local_addr().unwrap(), old_seed, "0.0.0.0:0")
                .await
                .unwrap();
        let local = client.socket.local_addr().unwrap();
        let old_peer = MapClient::connect_with_local(
            SocketAddr::from(([127, 0, 0, 1], local.port())),
            old_seed,
            "0.0.0.0:0",
        )
        .await
        .unwrap();
        old_peer.send_encrypted(&[], 1, 0).await.unwrap();
        client.recv_decrypted().await.unwrap();
        assert!(client.login_answered());

        client.retarget(new_server.local_addr().unwrap(), [6u8; 20]);
        assert!(
            !client.login_answered(),
            "a new connection starts unanswered"
        );
        let period = std::time::Duration::from_millis(30);
        client
            .start_login_retry(&fixture_args(), period, 60)
            .unwrap();
        let word = framing::FFXI_HEADER_SIZE + 6;
        let mut buf = vec![0u8; 2048];
        for _ in 0..2 {
            let (n, _) = tokio::time::timeout(period * 20, new_server.recv_from(&mut buf))
                .await
                .expect("the login is resent to the new server")
                .unwrap();
            assert_eq!(n, BOOTSTRAP_DATAGRAM_SIZE);
            assert_eq!(&buf[word..word + 2], &[1, 0], "retry word");
        }
    }
}
