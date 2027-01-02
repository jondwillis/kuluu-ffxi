//! In-house PlayOnline login: the TCP transport that carries the `ffxi-pol`
//! account handshake, and the entry `AuthClient` drives for the PlayOnline
//! auth flavor.
//!
//! Kuluu performs the PlayOnline account handshake itself and receives the
//! session Square Enix issues, the same way the Viewer does; no Viewer process
//! and no session file are involved. The wire layers live in `ffxi-pol`,
//! proven against a mock; this module is the socket that carries them and the
//! credential the player supplies.
//!
//! Running it contacts Square Enix's account servers with the player's own
//! account, so it is the player's action on their own machine, never Kuluu's
//! automated traffic. Nothing here is exercised by any automated run: the
//! wire layers are proven against an in-process mock, and only a player
//! signing in on their own machine reaches a real host.

use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use rand::SeedableRng as _;

use ffxi_pol::message::MessageHeader;
use ffxi_pol::transport::{ByteChannel, Connector, LobbySession, RetainedSession};

use crate::message_store::MessageStore;

/// The account the player signs in with. A PlayOnline account carries two
/// identities and the handshake uses both: the PlayOnline pair authenticates
/// the connection and the Square Enix pair authenticates the member. Neither
/// password is logged or persisted by this module.
#[derive(Clone, Default)]
pub struct Credentials {
    /// Eight characters, four capitals then four digits.
    pub playonline_id: String,
    pub playonline_password: String,
    /// The login name chosen for the Square Enix account, at most sixteen
    /// characters. The Viewer leaves it empty for an account that has none
    /// and requires it only when a one-time password is in use.
    pub square_enix_id: String,
    pub square_enix_password: String,
    /// The six characters of a security token, for an account that uses one.
    pub otp: Option<String>,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("playonline_id", &self.playonline_id)
            .field("playonline_password", &"<redacted>")
            .field("square_enix_id", &self.square_enix_id)
            .field("square_enix_password", &"<redacted>")
            .field("otp", &self.otp.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl Credentials {
    /// Check every width against the Viewer's own before any of it reaches a
    /// socket, so a mistyped field is named here rather than surfacing as a
    /// refusal from the account service.
    fn account(&self) -> Result<ffxi_pol::transport::Account> {
        let playonline_id: [u8; ffxi_pol::profile::MEMBER_ID_LEN] =
            self.playonline_id.as_bytes().try_into().map_err(|_| {
                anyhow!(
                    "a PlayOnline ID is exactly eight characters, four capitals then four digits"
                )
            })?;
        if !playonline_id
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            bail!("a PlayOnline ID uses capital letters and digits only");
        }
        if self.playonline_password.is_empty() {
            bail!("the PlayOnline password is required");
        }
        if self.playonline_password.len() > ffxi_pol::profile::SECRET_MAX_LEN {
            bail!("a PlayOnline password is at most 15 characters");
        }
        if self.square_enix_id.len() > ffxi_pol::profile::LOGIN_NAME_MAX {
            bail!(
                "a Square Enix ID is at most 16 characters; it is the login name chosen \
                 for the Square Enix account, not the email address it is reached at"
            );
        }
        if self.square_enix_password.is_empty() {
            bail!("the Square Enix password is required");
        }
        if self.otp.is_some() && self.square_enix_id.is_empty() {
            bail!("an account using a one-time password must give its Square Enix ID");
        }
        let otp = match &self.otp {
            None => None,
            Some(text) => Some(
                text.as_bytes()
                    .try_into()
                    .map_err(|_| anyhow!("a one-time password is exactly six characters"))?,
            ),
        };
        Ok(ffxi_pol::transport::Account {
            playonline_id,
            playonline_password: self.playonline_password.clone(),
            square_enix_id: self.square_enix_id.clone(),
            square_enix_password: self.square_enix_password.clone(),
            otp,
        })
    }
}

/// How long one request may take, from before its connection opens to the last
/// byte of its answer. The game measured the age of the whole request, so a
/// byte that arrives does not extend it
/// (docs/playonline-request-timeout-implement-084c-w680-20261226.md).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(100);

type Clock = Box<dyn Fn() -> Instant>;

/// The time limit of one request.
struct RequestDeadline {
    started: Instant,
    now: Clock,
}

impl RequestDeadline {
    fn start(now: Clock) -> Self {
        Self {
            started: now(),
            now,
        }
    }

    /// The time left, or [`ffxi_pol::Error::Timeout`] once there is none.
    fn remaining(&self) -> ffxi_pol::Result<Duration> {
        let age = (self.now)().saturating_duration_since(self.started);
        REQUEST_TIMEOUT
            .checked_sub(age)
            .filter(|left| !left.is_zero())
            .ok_or(ffxi_pol::Error::Timeout)
    }
}

/// A blocking stream whose reads and writes can be bounded.
trait TimedStream: Read + Write {
    fn limit_read(&self, limit: Duration) -> std::io::Result<()>;
    fn limit_write(&self, limit: Duration) -> std::io::Result<()>;
}

impl TimedStream for TcpStream {
    fn limit_read(&self, limit: Duration) -> std::io::Result<()> {
        self.set_read_timeout(Some(limit))
    }

    fn limit_write(&self, limit: Duration) -> std::io::Result<()> {
        self.set_write_timeout(Some(limit))
    }
}

/// Whether a bounded read or write should run again. The deadline decides
/// when the request ends, so a limit that expires is not itself a failure.
fn should_retry(error: &std::io::Error) -> bool {
    use std::io::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

/// The time one address may take to connect. An address that drops packets must not
/// use the time of the `addrs_left - 1` after it.
fn connect_share(left: Duration, addrs_left: usize) -> Duration {
    let share = left / u32::try_from(addrs_left.max(1)).unwrap_or(u32::MAX);
    // `connect_timeout` refuses a zero limit.
    share.max(Duration::from_millis(1))
}

/// A byte channel over a blocking socket that carries one request. The
/// handshake is a short request/response sequence, so it runs on a blocking
/// socket inside `spawn_blocking` rather than threading async through every
/// layer.
struct RequestChannel<S: TimedStream> {
    stream: BufReader<S>,
    deadline: RequestDeadline,
}

impl RequestChannel<TcpStream> {
    fn connect(host: &str, port: u16) -> ffxi_pol::Result<Self> {
        let deadline = RequestDeadline::start(Box::new(Instant::now));
        let failed = |e: std::io::Error| {
            ffxi_pol::Error::protocol(format!("connecting to {host}:{port}: {e}"))
        };
        let mut last = std::io::Error::from(std::io::ErrorKind::NotFound);
        let addrs: Vec<_> = (host, port).to_socket_addrs().map_err(failed)?.collect();
        for (tried, addr) in addrs.iter().enumerate() {
            let limit = connect_share(deadline.remaining()?, addrs.len() - tried);
            match TcpStream::connect_timeout(addr, limit) {
                Ok(stream) => return Ok(Self::new(stream, deadline)),
                Err(e) => last = e,
            }
        }
        deadline.remaining()?;
        Err(failed(last))
    }
}

impl<S: TimedStream> RequestChannel<S> {
    fn new(stream: S, deadline: RequestDeadline) -> Self {
        Self {
            stream: BufReader::new(stream),
            deadline,
        }
    }

    /// Reads at least one byte into `buf`, or 0 bytes once the peer has closed.
    fn read_some(&mut self, buf: &mut [u8]) -> ffxi_pol::Result<usize> {
        loop {
            let left = self.deadline.remaining()?;
            if self.stream.buffer().is_empty() {
                self.stream.get_ref().limit_read(left)?;
            }
            match self.stream.read(buf) {
                Ok(n) => return Ok(n),
                Err(e) if should_retry(&e) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl<S: TimedStream> ByteChannel for RequestChannel<S> {
    fn write_all(&mut self, mut buf: &[u8]) -> ffxi_pol::Result<()> {
        while !buf.is_empty() {
            let left = self.deadline.remaining()?;
            let stream = self.stream.get_mut();
            stream.limit_write(left)?;
            match stream.write(buf) {
                Ok(0) => return Err(std::io::Error::from(std::io::ErrorKind::WriteZero).into()),
                Ok(n) => buf = &buf[n..],
                Err(e) if should_retry(&e) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    fn read_line(&mut self) -> ffxi_pol::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut byte = [0u8; 1];
        while self.read_some(&mut byte)? != 0 {
            out.push(byte[0]);
            if byte[0] == b'\n' {
                break;
            }
        }
        if out.is_empty() {
            return Err(ffxi_pol::Error::protocol("connection closed before a line"));
        }
        Ok(out)
    }

    fn read_exact(&mut self, n: usize) -> ffxi_pol::Result<Vec<u8>> {
        let mut out = vec![0u8; n];
        let mut filled = 0;
        while filled < n {
            match self.read_some(&mut out[filled..])? {
                0 => {
                    return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
                }
                got => filled += got,
            }
        }
        Ok(out)
    }
}

/// Replaces every PlayOnline host name with one local address for a trial.
/// Unset in normal runs, so the player's account services are the only
/// PlayOnline hosts Kuluu reaches.
const HOST_OVERRIDE_ENV: &str = "KULUU_POL_HOST_OVERRIDE";

/// The host and port one PlayOnline connection dials. An override of `ADDR`
/// keeps the requested port; `ADDR:PORT` replaces both. An empty override
/// counts as unset.
fn dial_target(override_value: Option<&str>, host: &str, port: u16) -> (String, u16) {
    let Some(value) = override_value.map(str::trim).filter(|v| !v.is_empty()) else {
        return (host.to_string(), port);
    };
    match value.parse::<std::net::SocketAddr>() {
        Ok(addr) => (addr.ip().to_string(), addr.port()),
        Err(_) => (value.to_string(), port),
    }
}

/// Opens TCP channels to the PlayOnline account hosts the player names.
pub struct TcpConnector;

impl Connector for TcpConnector {
    fn connect(&mut self, host: &str, port: u16) -> ffxi_pol::Result<Box<dyn ByteChannel>> {
        let override_value = std::env::var(HOST_OVERRIDE_ENV).ok();
        let (host, port) = dial_target(override_value.as_deref(), host, port);
        Ok(Box::new(RequestChannel::connect(&host, port)?))
    }
}

/// Where the member's content ID list links one Content ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentLink {
    pub content_id: u32,
    /// The handle index the content record is registered to.
    pub handle: u8,
    /// The position among the handle's characters, which the game passes as
    /// the character.
    pub position: u8,
}

/// The links the game can use from a content ID list: FFXI characters with a
/// content ID that are registered to a handle.
fn content_links(records: &[ffxi_pol::content::ContentRecord]) -> Vec<ContentLink> {
    records
        .iter()
        .filter_map(|record| {
            let handle = record.linked_handle()?;
            Some(ContentLink {
                content_id: record.content_id,
                handle,
                position: record.handle_position,
            })
        })
        .collect()
}

enum Job {
    /// The lobby status request, sent once per sign-in after the lobby TCP
    /// connect. The reply is the lobby value and authCode.
    LobbyStatus(mpsc::Sender<Result<LobbySession>>),
    /// The character-select status request, for a content ID linked to a
    /// handle.
    CharacterSelected { content_id: u32 },
    /// Load the content ID list again, after a lobby operation that changes the
    /// roster.
    ReloadContentList(mpsc::Sender<()>),
    /// List the member's messages and take each one into the store.
    ReceiveMessages {
        store: MessageStore,
        reply: mpsc::Sender<Result<MessageReceipt>>,
    },
    #[cfg(test)]
    Flush(mpsc::Sender<()>),
}

/// What one pass over the member's messages did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MessageReceipt {
    /// Messages saved that the store did not hold.
    pub new: usize,
    /// Messages left on the service because a step failed.
    pub failed: usize,
}

/// Read one message, save it, and only then delete it from the service, so a
/// failed read or save leaves the service's copy. Returns whether the message
/// is new to the store.
fn receive_message(
    retained: &mut RetainedSession,
    connector: &mut dyn Connector,
    store: &MessageStore,
    header: &MessageHeader,
) -> Result<bool> {
    let body = match retained.read_message(connector, header) {
        Ok(body) => body,
        // The game ends such a message's job without an error.
        Err(ffxi_pol::Error::Status {
            status: ffxi_pol::profile::STATUS_NO_MESSAGE,
            ..
        }) => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let new = store.save_received(header, &body)?;
    // The message is saved, so a failed delete only means that the next list
    // names it again.
    if let Err(e) = retained.delete_message(connector, header) {
        tracing::warn!("PlayOnline message delete failed: {e}");
    }
    Ok(new)
}

/// One list, then one message at a time, the last listed first, as the
/// reference did (`docs/playonline-message-rows-implement-ae58-w19-20270102.md`).
/// A message that fails does not stop the others.
fn receive_messages(
    retained: &mut RetainedSession,
    connector: &mut dyn Connector,
    store: &MessageStore,
) -> Result<MessageReceipt> {
    let headers = retained.list_messages(connector, ffxi_pol::message::LIST_CAP)?;
    let mut receipt = MessageReceipt::default();
    for header in headers.iter().rev() {
        match receive_message(retained, connector, store, header) {
            Ok(new) => receipt.new += usize::from(new),
            Err(e) => {
                tracing::warn!("PlayOnline message not received: {e:#}");
                receipt.failed += 1;
            }
        }
    }
    Ok(receipt)
}

/// The PlayOnline sign-in kept for the game's life. A worker thread owns the
/// sign-in secrets and sends the status requests in order, so no caller waits
/// on the account service except for the lobby status. The thread drains its
/// queue and drops the secrets once every handle is gone.
#[derive(Clone)]
pub struct PolSession {
    jobs: mpsc::Sender<Job>,
    lobby: Arc<Mutex<Option<LobbySession>>>,
    links: Arc<Mutex<Vec<ContentLink>>>,
}

impl std::fmt::Debug for PolSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PolSession")
    }
}

impl PolSession {
    /// Keep a PlayOnline sign-in for the game's life, talking to the real
    /// account hosts.
    pub fn start(retained: RetainedSession) -> Self {
        Self::start_with(retained, Box::new(TcpConnector))
    }

    /// Keep a PlayOnline sign-in over a supplied connector.
    pub fn start_with(retained: RetainedSession, connector: Box<dyn Connector + Send>) -> Self {
        let (jobs, queue) = mpsc::channel();
        let lobby = Arc::new(Mutex::new(None));
        let links: Arc<Mutex<Vec<ContentLink>>> = Arc::default();
        let worker_lobby = Arc::clone(&lobby);
        let worker_links = Arc::clone(&links);
        let spawned = std::thread::Builder::new()
            .name("pol-status".into())
            .spawn(move || worker(retained, connector, queue, worker_lobby, worker_links));
        if let Err(e) = spawned {
            tracing::warn!("PlayOnline status requests are off: {e}");
        }
        Self { jobs, lobby, links }
    }

    /// The lobby value and authCode the lobby status reply yielded, if it has
    /// answered.
    pub fn lobby_session(&self) -> Option<LobbySession> {
        self.lobby.lock().ok().and_then(|held| *held)
    }

    /// Send the game's lobby status request after the lobby TCP connect and
    /// before the 0x26 login. A second call returns the first reply without
    /// sending again.
    pub async fn lobby_status(&self) -> Result<LobbySession> {
        let (reply, wait) = mpsc::channel();
        self.jobs
            .send(Job::LobbyStatus(reply))
            .map_err(|_| anyhow!("the PlayOnline status worker has stopped"))?;
        let session = tokio::task::spawn_blocking(move || wait.recv())
            .await
            .map_err(|e| anyhow!("PlayOnline lobby status wait: {e}"))?
            .map_err(|_| anyhow!("the PlayOnline status worker has stopped"))?;
        session
    }

    /// The reload the game makes after it registers, deletes or renames a
    /// character, before it asks for the character list
    /// (`docs/charts/lobby-content-list-reload.md`). The reply
    /// replaces the links; a refused or failed reload keeps them. Returns once
    /// the request has ended, so the caller's next request follows it.
    pub async fn reload_content_links(&self) {
        let (done, wait) = mpsc::channel();
        if self.jobs.send(Job::ReloadContentList(done)).is_err() {
            tracing::warn!("PlayOnline content ID list not reloaded: the worker has stopped");
            return;
        }
        if !matches!(
            tokio::task::spawn_blocking(move || wait.recv()).await,
            Ok(Ok(()))
        ) {
            tracing::warn!("PlayOnline content ID list reload did not finish");
        }
    }

    pub fn set_content_links(&self, links: Vec<ContentLink>) {
        if let Ok(mut held) = self.links.lock() {
            *held = links;
        }
    }

    /// The status the game sends on entering the world. The game sends it only
    /// for a Content ID that is linked to a handle.
    pub fn character_selected(&self, content_id: u32) {
        let _ = self.jobs.send(Job::CharacterSelected { content_id });
    }

    /// Take the member's new messages into `store` and delete them from the
    /// service. Nothing in Kuluu calls this, so a sign-in sends no message
    /// request: these requests have only met a mock, and the first live use
    /// needs the user's approval.
    pub async fn receive_messages(&self, store: MessageStore) -> Result<MessageReceipt> {
        let (reply, wait) = mpsc::channel();
        self.jobs
            .send(Job::ReceiveMessages { store, reply })
            .map_err(|_| anyhow!("the PlayOnline status worker has stopped"))?;
        tokio::task::spawn_blocking(move || wait.recv())
            .await
            .map_err(|e| anyhow!("PlayOnline message wait: {e}"))?
            .map_err(|_| anyhow!("the PlayOnline status worker has stopped"))?
    }

    #[cfg(test)]
    fn flush(&self) {
        let (done, wait) = mpsc::channel();
        self.jobs.send(Job::Flush(done)).unwrap();
        wait.recv().unwrap();
    }
}

/// A refusal or malformed reply leaves the links as they were, and the caller
/// carries on.
fn load_content_links(
    retained: &mut RetainedSession,
    connector: &mut dyn Connector,
    links: &Mutex<Vec<ContentLink>>,
) {
    match retained.content_list(connector) {
        Ok(records) => {
            if let Ok(mut held) = links.lock() {
                *held = content_links(&records);
            }
        }
        Err(e) => tracing::warn!("PlayOnline content ID list failed: {e}"),
    }
}

fn worker(
    mut retained: RetainedSession,
    mut connector: Box<dyn Connector + Send>,
    queue: mpsc::Receiver<Job>,
    lobby: Arc<Mutex<Option<LobbySession>>>,
    links: Arc<Mutex<Vec<ContentLink>>>,
) {
    for job in queue {
        match job {
            Job::LobbyStatus(reply) => {
                let cached = lobby.lock().ok().and_then(|held| *held);
                let result = match cached {
                    Some(session) => Ok(session),
                    None => {
                        let outcome =
                            retained
                                .lobby_status(connector.as_mut())
                                .inspect(|session| {
                                    if let Ok(mut held) = lobby.lock() {
                                        *held = Some(*session);
                                    }
                                });
                        // The character-select status takes its handle and
                        // position from this list. The game does not ask for it
                        // here: it finds the table already filled when it
                        // starts, and Kuluu has no Viewer to fill it
                        // (docs/playonline-content-id-list-implement-5f9d-w39-20261228.md).
                        if outcome.is_ok() {
                            load_content_links(&mut retained, connector.as_mut(), &links);
                        }
                        outcome
                    }
                };
                let _ = reply.send(result.map_err(|e| anyhow!("PlayOnline lobby status: {e}")));
            }
            Job::CharacterSelected { content_id } => {
                let link = links
                    .lock()
                    .ok()
                    .and_then(|held| held.iter().find(|l| l.content_id == content_id).copied());
                if let Some(link) = link {
                    let fields = retained
                        .status()
                        .character_selected(link.handle, link.position);
                    if let Err(e) = retained.send_status(connector.as_mut(), fields) {
                        tracing::warn!("PlayOnline character-select status failed: {e}");
                    }
                }
            }
            Job::ReloadContentList(done) => {
                load_content_links(&mut retained, connector.as_mut(), &links);
                let _ = done.send(());
            }
            Job::ReceiveMessages { store, reply } => {
                let _ = reply.send(receive_messages(&mut retained, connector.as_mut(), &store));
            }
            #[cfg(test)]
            Job::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// Sign in to a PlayOnline account, without the Viewer. The chat host is the
/// one the Viewer's own member records default to and the profile host is the
/// one the chat service routes the account to, so the caller names neither.
///
/// The sign-in sends no cmd 4 sub 5: the game sends its lobby status request
/// after the lobby TCP connect, and [`PolSession::lobby_status`] does so.
/// The account id stays zero: it is a LandSandBoat auth-server row, and the
/// PlayOnline stack has no equivalent to read one from.
pub async fn login(creds: Credentials) -> Result<crate::auth_client::AuthSession> {
    tokio::task::spawn_blocking(move || login_blocking(&creds))
        .await
        .context("in-house PlayOnline login task")?
}

fn login_blocking(creds: &Credentials) -> Result<crate::auth_client::AuthSession> {
    let account = creds.account()?;
    let outcome = ffxi_pol::transport::sign_in(
        &mut TcpConnector,
        &mut rand::rngs::StdRng::try_from_rng(&mut rand::rngs::SysRng)
            .map_err(|e| anyhow!("seeding the key-agreement generator: {e}"))?,
        &account,
        ffxi_pol::hosts::CHAT_HOST,
        &ffxi_pol::authcode::CommunityRequest::initial(),
    )
    .map_err(|e| anyhow!("PlayOnline account handshake: {e}"))?;

    tracing::info!(
        profile_host = %outcome.profile_host,
        world_index = outcome.selection.world_index,
        "in-house PlayOnline sign-in completed"
    );

    Ok(crate::auth_client::AuthSession {
        account_id: 0,
        session_hash: [0; crate::auth_client::SESSION_HASH_LEN],
        auth_code: crate::auth_client::LobbyAuthCode::NONE,
        playonline: Some(PolSession::start(outcome.retained)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::net::TcpListener;
    use std::rc::Rc;
    use std::thread;

    /// A service that sends one byte every `every`, or nothing at all. A read
    /// waits on the test clock, not on real time.
    struct SlowService {
        clock: Rc<Cell<Duration>>,
        limit: Cell<Duration>,
        every: Option<Duration>,
        next_byte_at: Duration,
    }

    impl Read for SlowService {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let gives_up = self.clock.get() + self.limit.get();
            match self.every {
                Some(every) if self.next_byte_at < gives_up => {
                    self.clock.set(self.clock.get().max(self.next_byte_at));
                    self.next_byte_at += every;
                    buf[0] = b'x';
                    Ok(1)
                }
                _ => {
                    self.clock.set(gives_up);
                    Err(std::io::ErrorKind::WouldBlock.into())
                }
            }
        }
    }

    impl Write for SlowService {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl TimedStream for SlowService {
        fn limit_read(&self, limit: Duration) -> std::io::Result<()> {
            self.limit.set(limit);
            Ok(())
        }

        fn limit_write(&self, _limit: Duration) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn slow_channel(every: Option<Duration>) -> (RequestChannel<SlowService>, Rc<Cell<Duration>>) {
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let epoch = Instant::now();
        let read_clock = clock.clone();
        let deadline = RequestDeadline::start(Box::new(move || epoch + read_clock.get()));
        let service = SlowService {
            clock: clock.clone(),
            limit: Cell::new(Duration::ZERO),
            every,
            next_byte_at: every.unwrap_or_default(),
        };
        (RequestChannel::new(service, deadline), clock)
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_silent_service_fails_the_request_at_100_seconds() {
        let (mut chan, clock) = slow_channel(None);
        chan.write_all(b"request").unwrap();
        let error = chan.read_exact(8).unwrap_err();
        assert_eq!(error.code(), Some(-260), "{error}");
        assert_eq!(clock.get(), 100 * SECOND);

        let (mut chan, clock) = slow_channel(None);
        assert_eq!(chan.read_line().unwrap_err().code(), Some(-260));
        assert_eq!(clock.get(), 100 * SECOND);
    }

    #[test]
    fn an_answer_before_100_seconds_completes_the_request() {
        let (mut chan, clock) = slow_channel(Some(99 * SECOND));
        assert_eq!(chan.read_exact(1).unwrap(), b"x");
        assert_eq!(clock.get(), 99 * SECOND);
    }

    /// The limit covers the whole request: a byte every 50 s never restarts it.
    #[test]
    fn a_byte_every_50_seconds_does_not_extend_the_request() {
        let (mut chan, clock) = slow_channel(Some(50 * SECOND));
        assert_eq!(chan.read_exact(4).unwrap_err().code(), Some(-260));
        assert_eq!(clock.get(), 100 * SECOND);
    }

    #[test]
    fn time_spent_before_the_first_send_counts() {
        let (mut chan, clock) = slow_channel(None);
        clock.set(100 * SECOND);
        assert_eq!(chan.write_all(b"request").unwrap_err().code(), Some(-260));

        let (mut chan, clock) = slow_channel(None);
        clock.set(100 * SECOND - Duration::from_millis(1));
        chan.write_all(b"request").unwrap();
        assert_eq!(chan.read_exact(1).unwrap_err().code(), Some(-260));
        assert_eq!(clock.get(), 100 * SECOND);
    }

    #[test]
    fn each_address_leaves_connect_time_for_the_next() {
        assert_eq!(connect_share(100 * SECOND, 2), 50 * SECOND);
        assert_eq!(connect_share(50 * SECOND, 1), 50 * SECOND);
        assert!(!connect_share(Duration::from_nanos(1), 2).is_zero());
    }

    #[test]
    fn the_tcp_channel_frames_lines_and_reads_exact_counts() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut got = [0u8; 5];
            std::io::Read::read_exact(&mut sock, &mut got).unwrap();
            assert_eq!(&got, b"PING\n");
            sock.write_all(b"first line\r\n").unwrap();
            sock.write_all(&[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
        });

        let mut chan = RequestChannel::connect(&addr.ip().to_string(), addr.port()).unwrap();
        chan.write_all(b"PING\n").unwrap();
        assert_eq!(chan.read_line().unwrap(), b"first line\r\n");
        assert_eq!(chan.read_exact(8).unwrap(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        server.join().unwrap();
    }

    #[test]
    fn a_host_override_replaces_the_playonline_host_and_keeps_the_port_by_default() {
        let (host, port) = dial_target(None, "pp007.pol.com", 51220);
        assert_eq!((host.as_str(), port), ("pp007.pol.com", 51220));
        let (host, port) = dial_target(Some("  "), "ci000.pol.com", 51240);
        assert_eq!((host.as_str(), port), ("ci000.pol.com", 51240));
        let (host, port) = dial_target(Some("127.0.0.1"), "ci000.pol.com", 51240);
        assert_eq!((host.as_str(), port), ("127.0.0.1", 51240));
        let (host, port) = dial_target(Some(" 127.0.0.1:58001 "), "pp007.pol.com", 51220);
        assert_eq!((host.as_str(), port), ("127.0.0.1", 58001));
    }

    // Placeholder credentials throughout: the id satisfies the format the
    // Viewer validates (four capitals, four digits, first character a check
    // letter over the rest) without being anyone's.
    fn creds() -> Credentials {
        Credentials {
            playonline_id: "XAAA0000".to_string(),
            playonline_password: "polsecret".to_string(),
            square_enix_id: "TESTMEMBER".to_string(),
            square_enix_password: "sqexsecret".to_string(),
            otp: Some("123456".to_string()),
        }
    }

    #[test]
    fn credentials_never_print_a_password() {
        let shown = format!("{:?}", creds());
        assert!(shown.contains("XAAA0000"));
        assert!(shown.contains("TESTMEMBER"));
        for secret in ["polsecret", "sqexsecret", "123456"] {
            assert!(!shown.contains(secret), "{secret} leaked into {shown}");
        }
    }

    #[test]
    fn an_account_carries_both_identities_and_rejects_wrong_widths() {
        let account = creds().account().unwrap();
        assert_eq!(&account.playonline_id, b"XAAA0000");
        assert_eq!(account.square_enix_id, "TESTMEMBER");
        assert_eq!(account.otp, Some(*b"123456"));

        let mut short = creds();
        short.playonline_id = "XAAA000".to_string();
        assert!(short.account().is_err());

        let mut bad_otp = creds();
        bad_otp.otp = Some("12345".to_string());
        assert!(bad_otp.account().is_err());
    }

    #[test]
    fn a_full_width_square_enix_id_is_accepted_and_an_email_is_refused() {
        let mut long = creds();
        long.square_enix_id = "SIXTEENCHARSXYZ0".to_string();
        assert!(long.account().is_ok());

        let mut email = creds();
        email.square_enix_id = "someone@example.com".to_string();
        let err = match email.account() {
            Ok(_) => panic!("an email address should not pass as a Square Enix id"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("not the email address"), "{err}");
    }

    #[test]
    fn a_square_enix_id_is_optional_unless_a_token_is_in_use() {
        let mut no_id = creds();
        no_id.square_enix_id.clear();
        no_id.otp = None;
        assert!(no_id.account().is_ok());

        no_id.otp = Some("123456".to_string());
        assert!(no_id.account().is_err());
    }

    #[test]
    fn a_malformed_playonline_id_is_named_before_anything_is_sent() {
        for bad in ["xaaa0000", "XAAA000", "XAAA-000"] {
            let mut c = creds();
            c.playonline_id = bad.to_string();
            assert!(c.account().is_err(), "{bad} should not pass");
        }
    }

    const TEST_KEY: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
    const TEST_IV: (u32, u32) = (0x1122_3344, 0x5566_7788);
    const TOKEN: [u8; 4] = [0xDE, 0xAD, 0xBE, 0xEF];

    /// One profile connection the mock answered: the host and port dialled
    /// and each request body opened from its checksum, with its transaction.
    #[derive(Default)]
    struct Recorder {
        dialled: Vec<(String, u16)>,
        bodies: Vec<(u8, u8, Vec<u8>)>,
        content_status: Option<u8>,
        content_table: Option<Vec<u8>>,
        /// The headers the list names, and each one's body.
        messages: Vec<(MessageHeader, Vec<u8>)>,
        /// Refuse the read of this header with this status.
        refused_read: Option<(MessageHeader, u8)>,
        /// The folder whose file count each delete request records.
        watched_dir: Option<std::path::PathBuf>,
        files_at_delete: Vec<usize>,
    }

    struct MockConnector(Arc<Mutex<Recorder>>);

    impl Connector for MockConnector {
        fn connect(&mut self, host: &str, port: u16) -> ffxi_pol::Result<Box<dyn ByteChannel>> {
            self.0
                .lock()
                .unwrap()
                .dialled
                .push((host.to_string(), port));
            Ok(Box::new(MockChannel {
                recorder: Arc::clone(&self.0),
                cipher: None,
                header: None,
                outbound: Vec::new(),
            }))
        }
    }

    struct MockChannel {
        recorder: Arc<Mutex<Recorder>>,
        cipher: Option<ffxi_pol::crypto::PolBlowfish>,
        header: Option<(u8, u8, usize)>,
        outbound: Vec<u8>,
    }

    impl MockChannel {
        fn reply(&mut self, body: Vec<u8>) {
            self.reply_status(0, body);
        }

        fn reply_status(&mut self, status: u8, body: Vec<u8>) {
            let cipher = self.cipher.as_mut().unwrap();
            let mut head = [0u8; 0x18];
            head[0x01] = status;
            head[0x04..0x08].copy_from_slice(&(body.len() as u32).to_le_bytes());
            self.outbound
                .extend_from_slice(&cipher.stream(&head, ffxi_pol::crypto::StreamReset::Boundary));
            if !body.is_empty() {
                self.outbound.extend_from_slice(
                    &cipher.stream(&body, ffxi_pol::crypto::StreamReset::Continue),
                );
            }
        }
    }

    impl MockChannel {
        fn serve_message(&mut self, opcode: u8, request: &[u8]) {
            if opcode == ffxi_pol::profile::MESSAGE_LIST.opcode {
                let messages = self.recorder.lock().unwrap().messages.clone();
                let mut body = vec![0u8; 8];
                body[..4].copy_from_slice(&(messages.len() as u32).to_le_bytes());
                for (header, _) in messages {
                    let mut record = [0u8; ffxi_pol::message::RECORD_LEN];
                    record[0x08..0x08 + ffxi_pol::message::NAME_LEN]
                        .copy_from_slice(header.file_name().as_bytes());
                    body.extend_from_slice(&record);
                }
                self.reply(ffxi_pol::profile::seal_body(&body));
            } else if opcode == ffxi_pol::profile::MESSAGE_READ.opcode {
                let named = MessageHeader::from_file_name(&request[0x14..]).unwrap();
                let (refused, body) = {
                    let r = self.recorder.lock().unwrap();
                    let refused = r.refused_read.filter(|(h, _)| *h == named);
                    let body = r.messages.iter().find(|(h, _)| *h == named).unwrap();
                    (refused, body.1.clone())
                };
                match refused {
                    Some((_, status)) => self.reply_status(status, Vec::new()),
                    None => self.reply(ffxi_pol::profile::seal_body(&body)),
                }
            } else {
                let mut r = self.recorder.lock().unwrap();
                if let Some(dir) = r.watched_dir.clone() {
                    let files = std::fs::read_dir(dir).map_or(0, |d| d.count());
                    r.files_at_delete.push(files);
                }
                drop(r);
                self.reply(Vec::new());
            }
        }
    }

    impl ByteChannel for MockChannel {
        fn write_all(&mut self, buf: &[u8]) -> ffxi_pol::Result<()> {
            if self.cipher.is_none() {
                // The plaintext connect handshake: reply with the token.
                let mut head = [0u8; 0x18];
                head[0x14..0x18].copy_from_slice(&TOKEN);
                self.outbound.extend_from_slice(&head);
                self.cipher = Some(ffxi_pol::crypto::PolBlowfish::new(&TEST_KEY, TEST_IV));
                return Ok(());
            }
            let cipher = self.cipher.as_mut().unwrap();
            match self.header {
                None => {
                    let plain = cipher.stream(buf, ffxi_pol::crypto::StreamReset::Boundary);
                    let category = plain[0x01];
                    let opcode = plain[0x02];
                    let declared =
                        u32::from_le_bytes(plain[0x04..0x08].try_into().unwrap()) as usize;
                    self.header = Some((category, opcode, declared));
                    if declared == 0 {
                        let (c, o, _) = self.header.take().unwrap();
                        self.recorder
                            .lock()
                            .unwrap()
                            .bodies
                            .push((c, o, Vec::new()));
                        if (c, o) == (1, 3) {
                            let (status, table) = {
                                let r = self.recorder.lock().unwrap();
                                (r.content_status, r.content_table.clone())
                            };
                            if let Some(status) = status {
                                self.reply_status(status, Vec::new());
                            } else {
                                let table = table.unwrap_or_else(|| vec![0u8; 0x68 * 64]);
                                let mut body = vec![0u8; 8];
                                body[0] = (table.len() / 0x68) as u8;
                                body.extend_from_slice(&table);
                                self.reply(body);
                            }
                        } else {
                            self.reply(Vec::new());
                        }
                    }
                }
                Some(_) => {
                    let (category, opcode, _) = self.header.take().unwrap();
                    let plain = cipher.stream(buf, ffxi_pol::crypto::StreamReset::Continue);
                    let payload = ffxi_pol::profile::open_body(&plain)?;
                    self.recorder
                        .lock()
                        .unwrap()
                        .bodies
                        .push((category, opcode, payload.clone()));
                    if category == ffxi_pol::profile::MESSAGE_LIST.category {
                        self.serve_message(opcode, &payload);
                    } else {
                        let reply = ffxi_pol::profile::seal_body(&[0x33u8; 0x1c]);
                        self.reply(reply);
                    }
                }
            }
            Ok(())
        }

        fn read_line(&mut self) -> ffxi_pol::Result<Vec<u8>> {
            Err(ffxi_pol::Error::protocol(
                "the profile mock is frame-oriented",
            ))
        }

        fn read_exact(&mut self, n: usize) -> ffxi_pol::Result<Vec<u8>> {
            if self.outbound.len() < n {
                return Err(ffxi_pol::Error::protocol(
                    "the profile mock has nothing to send",
                ));
            }
            Ok(self.outbound.drain(..n).collect())
        }
    }

    fn retained() -> RetainedSession {
        RetainedSession::new(
            ffxi_pol::crypto::PolBlowfish::new(&TEST_KEY, TEST_IV),
            [0; ffxi_pol::chat::POL_ADDRESS_LEN],
            0x5FED_C0DE,
            TEST_KEY,
            7,
            "pp007.pol.com".to_string(),
            *b"EFKAOYMJ",
            b"polpass".to_vec(),
            ffxi_pol::status::StatusFields::initial(),
        )
    }

    #[tokio::test]
    async fn the_lobby_status_is_sent_once_with_the_games_lobby_form() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        let first = session.lobby_status().await.unwrap();
        let second = session.lobby_status().await.unwrap();
        assert_eq!(first, second);
        let r = recorder.lock().unwrap();
        assert_eq!(
            r.dialled,
            vec![
                ("pp007.pol.com".to_string(), ffxi_pol::profile::PORT),
                ("pp007.pol.com".to_string(), ffxi_pol::profile::PORT),
            ]
        );
        assert_eq!(r.bodies.len(), 2);
        assert_eq!((r.bodies[0].0, r.bodies[0].1), (4, 5));
        assert_eq!(&r.bodies[0].2[0x10..0x1A], &[0, 0, 0, 1, 1, 0, 1, 0, 1, 1]);
        assert_eq!((r.bodies[1].0, r.bodies[1].1), (1, 3));
        assert!(r.bodies[1].2.is_empty());
        assert_eq!(first.value, [0x33; 16]);
        assert_eq!(session.lobby_session(), Some(first));
    }

    #[tokio::test]
    async fn character_select_sends_a_second_status_on_the_same_cipher() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        let lobby = session.lobby_status().await.unwrap();
        session.set_content_links(vec![ContentLink {
            content_id: 77,
            handle: 2,
            position: 4,
        }]);
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.dialled.len(), 3);
        assert_eq!(r.bodies.len(), 3);
        assert_eq!(&r.bodies[0].2[0x10..0x1A], &[0, 0, 0, 1, 1, 0, 1, 0, 1, 1]);
        assert_eq!(&r.bodies[2].2[0x10..0x14], &[2, 1, 4, 1]);
        assert_eq!(&r.bodies[2].2[0x14..0x16], &[1, 0]);
        assert_eq!(r.bodies[2].2[0x16], 1);
        assert_eq!(&r.bodies[2].2[0x18..0x1A], &[1, 1]);
        assert_eq!(lobby.value, [0x33; 16]);
    }

    /// One wire record: content ID 77 at index 5, registered to handle 2 at
    /// position 3.
    fn content_table() -> Vec<u8> {
        let mut record = vec![0u8; 0x68];
        record[..0x14]
            .copy_from_slice(&[5, 0, 0, 0, 1, 2, 3, 0, 1, 0, 0, 0, 7, 0, 7, 0, 77, 0, 0, 0]);
        record
    }

    #[tokio::test]
    async fn content_list_fills_the_character_select_link() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        recorder.lock().unwrap().content_table = Some(content_table());
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        session.lobby_status().await.unwrap();
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.bodies.len(), 3);
        assert_eq!((r.bodies[1].0, r.bodies[1].1), (1, 3));
        assert_eq!((r.bodies[2].0, r.bodies[2].1), (4, 5));
        assert_eq!(&r.bodies[2].2[0x10..0x14], &[2, 1, 3, 1]);
        assert_eq!(&r.bodies[2].2[0x14..0x16], &[1, 0]);
        assert_eq!(r.bodies[2].2[0x16], 1);
        assert_eq!(&r.bodies[2].2[0x18..0x1A], &[1, 1]);
    }

    #[tokio::test]
    async fn a_refused_content_list_keeps_the_old_links() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        recorder.lock().unwrap().content_status = Some(0x70);
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        session.set_content_links(vec![ContentLink {
            content_id: 77,
            handle: 1,
            position: 3,
        }]);
        session.lobby_status().await.unwrap();
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.bodies.len(), 3);
        assert_eq!((r.bodies[1].0, r.bodies[1].1), (1, 3));
        assert_eq!((r.bodies[2].0, r.bodies[2].1), (4, 5));
        assert_eq!(&r.bodies[2].2[0x10..0x14], &[1, 1, 3, 1]);
    }

    #[tokio::test]
    async fn a_reload_sends_one_content_list_and_uses_its_links() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        session.lobby_status().await.unwrap();
        recorder.lock().unwrap().content_table = Some(content_table());
        session.reload_content_links().await;
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.bodies.len(), 4);
        assert_eq!((r.bodies[2].0, r.bodies[2].1), (1, 3));
        assert!(r.bodies[2].2.is_empty());
        assert_eq!(&r.bodies[3].2[0x10..0x14], &[2, 1, 3, 1]);
    }

    #[tokio::test]
    async fn a_refused_reload_keeps_the_old_links() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        recorder.lock().unwrap().content_table = Some(content_table());
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        session.lobby_status().await.unwrap();
        recorder.lock().unwrap().content_status = Some(0x70);
        session.reload_content_links().await;
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.bodies.len(), 4);
        assert_eq!(&r.bodies[3].2[0x10..0x14], &[2, 1, 3, 1]);
    }

    #[tokio::test]
    async fn an_unlinked_content_id_sends_no_character_select_status() {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        let session =
            PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(&recorder))));
        session.character_selected(77);
        session.flush();
        assert!(recorder.lock().unwrap().dialled.is_empty());
    }

    /// A received message whose body is `body`, sent at `sent_at`.
    fn message(sent_at: u32, body: &[u8]) -> (MessageHeader, Vec<u8>) {
        let mut wire = [0u8; ffxi_pol::message::HEADER_LEN];
        wire[0x34..0x38].copy_from_slice(&sent_at.to_le_bytes());
        wire[0x38..0x3C].copy_from_slice(&(body.len() as u32).to_le_bytes());
        wire[0x3E..0x40].copy_from_slice(&0x8000u16.to_le_bytes());
        (MessageHeader::from_wire(wire), body.to_vec())
    }

    fn two_messages() -> Arc<Mutex<Recorder>> {
        let recorder = Arc::new(Mutex::new(Recorder::default()));
        recorder.lock().unwrap().messages =
            vec![message(10, b"a\x07first\0"), message(20, b"b\x07second\0")];
        recorder
    }

    fn session_over(recorder: &Arc<Mutex<Recorder>>) -> PolSession {
        PolSession::start_with(retained(), Box::new(MockConnector(Arc::clone(recorder))))
    }

    /// The message requests as (opcode, send time of the named header).
    fn message_requests(recorder: &Recorder) -> Vec<(u8, Option<u32>)> {
        recorder
            .bodies
            .iter()
            .filter(|body| body.0 == ffxi_pol::profile::MESSAGE_LIST.category)
            .map(|(_, opcode, payload)| {
                let named = MessageHeader::from_file_name(&payload[0x14..]);
                (*opcode, named.ok().map(|header| header.sent_at()))
            })
            .collect()
    }

    #[tokio::test]
    async fn each_message_is_saved_before_it_is_deleted_last_listed_first() {
        let root = tempfile::tempdir().unwrap();
        let recorder = two_messages();
        recorder.lock().unwrap().watched_dir = Some(root.path().join("r").join("b"));
        let store = MessageStore::new(root.path());
        let receipt = session_over(&recorder)
            .receive_messages(store.clone())
            .await
            .unwrap();
        assert_eq!(receipt, MessageReceipt { new: 2, failed: 0 });
        let r = recorder.lock().unwrap();
        assert_eq!(
            message_requests(&r),
            [
                (3, None),
                (0, Some(20)),
                (2, Some(20)),
                (0, Some(10)),
                (2, Some(10))
            ]
        );
        assert_eq!(r.files_at_delete, [1, 2]);
        let saved: Vec<_> = r.messages.iter().map(|(header, _)| *header).collect();
        assert_eq!(store.unread().unwrap(), saved);
    }

    #[tokio::test]
    async fn a_failed_save_sends_no_delete() {
        let root = tempfile::tempdir().unwrap();
        // A file where the store's folder belongs makes every save fail.
        let blocked = root.path().join("messages");
        std::fs::write(&blocked, b"").unwrap();
        let recorder = two_messages();
        let receipt = session_over(&recorder)
            .receive_messages(MessageStore::new(blocked))
            .await
            .unwrap();
        assert_eq!(receipt, MessageReceipt { new: 0, failed: 2 });
        assert_eq!(
            message_requests(&recorder.lock().unwrap()),
            [(3, None), (0, Some(20)), (0, Some(10))]
        );
    }

    #[tokio::test]
    async fn a_failed_read_keeps_that_message_on_the_service() {
        for (status, failed) in [(0x70, 1), (ffxi_pol::profile::STATUS_NO_MESSAGE, 0)] {
            let root = tempfile::tempdir().unwrap();
            let recorder = two_messages();
            {
                let mut r = recorder.lock().unwrap();
                r.refused_read = Some((r.messages[1].0, status));
            }
            let receipt = session_over(&recorder)
                .receive_messages(MessageStore::new(root.path()))
                .await
                .unwrap();
            assert_eq!(receipt, MessageReceipt { new: 1, failed });
            assert_eq!(
                message_requests(&recorder.lock().unwrap()),
                [(3, None), (0, Some(20)), (0, Some(10)), (2, Some(10))]
            );
        }
    }

    #[tokio::test]
    async fn a_default_login_sends_no_message_request() {
        let recorder = two_messages();
        recorder.lock().unwrap().content_table = Some(content_table());
        let session = session_over(&recorder);
        session.lobby_status().await.unwrap();
        session.character_selected(77);
        session.flush();
        let r = recorder.lock().unwrap();
        assert_eq!(r.bodies.len(), 3);
        assert!(message_requests(&r).is_empty());
    }
}
