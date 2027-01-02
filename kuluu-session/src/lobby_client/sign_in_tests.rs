//! The server's side of a sign-in for the lobby tests, and the order of the
//! client's requests in it.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::tests::{
    charlist_packet, chr_info2_packet, key_packet, slot, view_error_packet, view_ok_packet,
    FAKE_EXCODE_SERVER, ROSTER_CHAR_ID, ROSTER_CHAR_NAME, ROSTER_WORLD, SESSION_HASH,
};
use super::*;
use crate::auth_client::LobbyAuthCode;
use std::sync::Arc;

pub(super) async fn read_data_hello(data: &mut TcpStream) {
    let mut hello = [0u8; IXFF_HEADER_SIZE];
    data.read_exact(&mut hello).await.unwrap();
    assert_eq!(hello[0], DATA_CMD_HELLO);
    assert_eq!(&hello[12..28], &SESSION_HASH);
}

async fn read_login(view: &mut TcpStream) {
    let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
    view.read_exact(&mut login).await.unwrap();
    assert_eq!(&login[8..12], &VIEW_CMD_LOBBY_LOGIN.to_le_bytes());
}

async fn read_passwd_request(view: &mut TcpStream, command: u32) {
    let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
    view.read_exact(&mut request).await.unwrap();
    assert_eq!(&request[8..12], &command.to_le_bytes());
    assert_eq!(&request[12..28], &SESSION_HASH);
}

/// The server's side of a list request on an open lobby session: the 0x1F,
/// the 0x01, the 0xA1 and the list.
pub(super) async fn serve_list_again(
    view: &mut TcpStream,
    data: &mut TcpStream,
    roster: &[CharSlot],
) {
    let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
    view.read_exact(&mut request).await.unwrap();
    assert_eq!(&request[8..12], &VIEW_CMD_PLAYER_DATA.to_le_bytes());
    data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
        .await
        .unwrap();
    let mut char_list = [0u8; IXFF_HEADER_SIZE];
    data.read_exact(&mut char_list).await.unwrap();
    assert_eq!(char_list[0], DATA_CMD_CHAR_LIST);
    data.write_all(&charlist_packet(roster.len() as u8))
        .await
        .unwrap();
    view.write_all(&chr_info2_packet(roster)).await.unwrap();
}

async fn read_char_list_request(data: &mut TcpStream) {
    let mut request = [0u8; IXFF_HEADER_SIZE];
    data.read_exact(&mut request).await.unwrap();
    assert_eq!(request[0], DATA_CMD_CHAR_LIST);
    assert_eq!(&request[12..28], &SESSION_HASH);
}

fn world_list_packet() -> Vec<u8> {
    let mut packet = vec![0u8; WORLD_ENTRIES_OFFSET + WORLD_ENTRY_SIZE];
    let size = packet.len() as u32;
    packet[0..4].copy_from_slice(&size.to_le_bytes());
    packet[4..8].copy_from_slice(&IXFF_TERMINATOR.to_le_bytes());
    packet[8..12].copy_from_slice(&VIEW_RESP_WORLD_LIST.to_le_bytes());
    packet[WORLD_COUNT_OFFSET..WORLD_ENTRIES_OFFSET].copy_from_slice(&1u32.to_le_bytes());
    packet[WORLD_ENTRIES_OFFSET + 4..WORLD_ENTRIES_OFFSET + 4 + ROSTER_WORLD.len()]
        .copy_from_slice(ROSTER_WORLD.as_bytes());
    packet
}

/// The server's side of one sign-in on an open data connection, from the
/// 0x26 to the 0x23.
pub(super) async fn serve_character_list(
    view: &mut TcpStream,
    data: &mut TcpStream,
    roster: &[CharSlot],
) {
    read_login(view).await;
    view.write_all(&key_packet(FAKE_EXCODE_SERVER))
        .await
        .unwrap();
    read_passwd_request(view, VIEW_CMD_PLAYER_DATA).await;
    data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
        .await
        .unwrap();
    read_char_list_request(data).await;
    data.write_all(&charlist_packet(roster.len() as u8))
        .await
        .unwrap();
    view.write_all(&chr_info2_packet(roster)).await.unwrap();
    read_passwd_request(view, VIEW_CMD_WORLD_LIST).await;
    view.write_all(&world_list_packet()).await.unwrap();
}

/// [`serve_character_list`] on a data connection that has just opened.
pub(super) async fn serve_sign_in(view: &mut TcpStream, data: &mut TcpStream, roster: &[CharSlot]) {
    read_data_hello(data).await;
    serve_character_list(view, data, roster).await;
}

#[tokio::test]
async fn each_sign_in_step_covers_its_requests_whether_a_reply_is_fast_or_slow() {
    const SLOW_REPLY: std::time::Duration = std::time::Duration::from_millis(100);
    for slow in [VIEW_CMD_PLAYER_DATA, VIEW_CMD_WORLD_LIST] {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = LobbyClient::new(
            "127.0.0.1",
            data.local_addr().unwrap().port(),
            view.local_addr().unwrap().port(),
        );
        let steps = client.sign_in_steps();
        let server = async {
            let (mut view, _) = view.accept().await.unwrap();
            let (mut data, _) = data.accept().await.unwrap();
            read_data_hello(&mut data).await;
            read_login(&mut view).await;
            assert_eq!(*steps.borrow(), SignInStep::Connection);
            view.write_all(&key_packet(FAKE_EXCODE_SERVER))
                .await
                .unwrap();
            read_passwd_request(&mut view, VIEW_CMD_PLAYER_DATA).await;
            assert_eq!(*steps.borrow(), SignInStep::PlayerData);
            data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
                .await
                .unwrap();
            read_char_list_request(&mut data).await;
            data.write_all(&charlist_packet(1)).await.unwrap();
            if slow == VIEW_CMD_PLAYER_DATA {
                tokio::time::sleep(SLOW_REPLY).await;
            }
            assert_eq!(*steps.borrow(), SignInStep::PlayerData);
            view.write_all(&chr_info2_packet(&[slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)]))
                .await
                .unwrap();
            read_passwd_request(&mut view, VIEW_CMD_WORLD_LIST).await;
            if slow == VIEW_CMD_WORLD_LIST {
                tokio::time::sleep(SLOW_REPLY).await;
            }
            assert_eq!(*steps.borrow(), SignInStep::ServerData);
            view.write_all(&world_list_packet()).await.unwrap();
            (view, data)
        };
        let auth = AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
            playonline: None,
        };
        let (_sockets, handle) = tokio::join!(server, client.open(&auth));
        assert_eq!(handle.unwrap().chars().len(), 1);
    }
}

/// The server refuses the first `refusals` 0x1F requests with `code`, as it
/// does while it has not read the 0xFE.
async fn open_after_refusals(refusals: u32, code: u16) -> Result<LobbyHandle> {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    );
    let server = tokio::spawn(async move {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        read_data_hello(&mut data).await;
        read_login(&mut view).await;
        view.write_all(&key_packet(FAKE_EXCODE_SERVER))
            .await
            .unwrap();
        for _ in 0..refusals {
            read_passwd_request(&mut view, VIEW_CMD_PLAYER_DATA).await;
            view.write_all(&view_error_packet(code)).await.unwrap();
        }
        read_passwd_request(&mut view, VIEW_CMD_PLAYER_DATA).await;
        data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
            .await
            .unwrap();
        read_char_list_request(&mut data).await;
        data.write_all(&charlist_packet(1)).await.unwrap();
        view.write_all(&chr_info2_packet(&[slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)]))
            .await
            .unwrap();
        read_passwd_request(&mut view, VIEW_CMD_WORLD_LIST).await;
        view.write_all(&world_list_packet()).await.unwrap();
    });
    let auth = AuthSession {
        account_id: 42,
        session_hash: SESSION_HASH,
        auth_code: LobbyAuthCode::NONE,
        playonline: None,
    };
    let opened = client.open(&auth).await;
    server.abort();
    opened
}

#[tokio::test]
async fn a_player_data_request_that_overtakes_the_hello_is_sent_again() {
    let handle = open_after_refusals(2, lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER)
        .await
        .unwrap();
    assert_eq!(handle.chars().len(), 1);
}

#[tokio::test]
async fn another_refusal_of_the_player_data_request_ends_the_sign_in() {
    let err = open_after_refusals(1, lobby_error::CHARACTER_ALREADY_LOGGED_IN)
        .await
        .err()
        .expect("the sign-in fails");
    assert_eq!(
        LobbyRefusal::of(&err).map(|refusal| refusal.code),
        Some(lobby_error::CHARACTER_ALREADY_LOGGED_IN)
    );
}

const STATUS_KEY: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const STATUS_IV: (u32, u32) = (0x1122_3344, 0x5566_7788);
const STATUS_VALUE: [u8; 16] = [0x33; 16];

/// A profile connector that answers the connect handshake and one status
/// transaction with the fixed lobby value, recording each request body.
struct StatusMock(Arc<std::sync::Mutex<Vec<Vec<u8>>>>);

impl ffxi_pol::transport::Connector for StatusMock {
    fn connect(
        &mut self,
        _host: &str,
        _port: u16,
    ) -> ffxi_pol::Result<Box<dyn ffxi_pol::transport::ByteChannel>> {
        Ok(Box::new(StatusChannel {
            bodies: Arc::clone(&self.0),
            cipher: None,
            header: None,
            outbound: Vec::new(),
        }))
    }
}

struct StatusChannel {
    bodies: Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
    cipher: Option<ffxi_pol::crypto::PolBlowfish>,
    header: Option<(u8, u8, usize)>,
    outbound: Vec<u8>,
}

impl StatusChannel {
    fn reply(&mut self, body: Vec<u8>) {
        let cipher = self.cipher.as_mut().unwrap();
        let mut head = [0u8; 0x18];
        head[0x04..0x08].copy_from_slice(&(body.len() as u32).to_le_bytes());
        self.outbound
            .extend_from_slice(&cipher.stream(&head, ffxi_pol::crypto::StreamReset::Boundary));
        if !body.is_empty() {
            self.outbound
                .extend_from_slice(&cipher.stream(&body, ffxi_pol::crypto::StreamReset::Continue));
        }
    }
}

impl ffxi_pol::transport::ByteChannel for StatusChannel {
    fn write_all(&mut self, buf: &[u8]) -> ffxi_pol::Result<()> {
        if self.cipher.is_none() {
            let mut head = [0u8; 0x18];
            head[0x14..0x18].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
            self.outbound.extend_from_slice(&head);
            self.cipher = Some(ffxi_pol::crypto::PolBlowfish::new(&STATUS_KEY, STATUS_IV));
            return Ok(());
        }
        let cipher = self.cipher.as_mut().unwrap();
        match self.header {
            None => {
                let plain = cipher.stream(buf, ffxi_pol::crypto::StreamReset::Boundary);
                let category = plain[0x01];
                let opcode = plain[0x02];
                let declared = u32::from_le_bytes(plain[0x04..0x08].try_into().unwrap()) as usize;
                self.header = Some((category, opcode, declared));
                if declared == 0 {
                    self.header.take();
                    self.bodies.lock().unwrap().push(Vec::new());
                    if (category, opcode) == (1, 3) {
                        let table = vec![0u8; 0x68 * 64];
                        let mut body = vec![0u8; 8];
                        body[0] = 64;
                        body.extend_from_slice(&ffxi_pol::profile::seal_body(&table));
                        self.reply(body);
                    } else {
                        self.reply(Vec::new());
                    }
                }
            }
            Some(_) => {
                self.header.take();
                let plain = cipher.stream(buf, ffxi_pol::crypto::StreamReset::Continue);
                let payload = ffxi_pol::profile::open_body(&plain)?;
                self.bodies.lock().unwrap().push(payload);
                let reply = ffxi_pol::profile::seal_body(&[0x33u8; 0x1c]);
                self.reply(reply);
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

/// A PlayOnline sign-in over [`StatusMock`], and the request bodies it sent.
fn playonline_auth() -> (AuthSession, Arc<std::sync::Mutex<Vec<Vec<u8>>>>) {
    let bodies = Arc::new(std::sync::Mutex::new(Vec::new()));
    let retained = ffxi_pol::transport::RetainedSession::new(
        ffxi_pol::crypto::PolBlowfish::new(&STATUS_KEY, STATUS_IV),
        [0; ffxi_pol::chat::POL_ADDRESS_LEN],
        0x5FED_C0DE,
        STATUS_KEY,
        7,
        "pp007.pol.com".to_string(),
        *b"EFKAOYMJ",
        b"polpass".to_vec(),
        ffxi_pol::status::StatusFields::initial(),
    );
    let pol = crate::pol_inhouse::PolSession::start_with(
        retained,
        Box::new(StatusMock(Arc::clone(&bodies))),
    );
    let auth = AuthSession {
        account_id: 42,
        session_hash: SESSION_HASH,
        auth_code: LobbyAuthCode::NONE,
        playonline: Some(pol),
    };
    (auth, bodies)
}

/// The server's side of a PlayOnline sign-in, from the data hello to the 0x23.
async fn serve_playonline_sign_in(view: &mut TcpStream, data: &mut TcpStream) {
    // The data hello carries the status reply's lobby value, so the
    // status request answered after the TCP connects and before the 0x26.
    let mut hello = [0u8; IXFF_HEADER_SIZE];
    data.read_exact(&mut hello).await.unwrap();
    assert_eq!(hello[0], DATA_CMD_HELLO);
    assert_eq!(&hello[12..28], &STATUS_VALUE);
    let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
    view.read_exact(&mut login).await.unwrap();
    assert_eq!(&login[8..12], &VIEW_CMD_LOBBY_LOGIN.to_le_bytes());
    let expected = ffxi_auth_code();
    assert_eq!(
        &login[LOBBY_LOGIN_AUTH_CODE_OFFSET..LOBBY_LOGIN_AUTH_CODE_OFFSET + LOBBY_AUTH_CODE_LEN],
        &expected[..]
    );
    view.write_all(&key_packet(FAKE_EXCODE_SERVER))
        .await
        .unwrap();
    let mut player_data = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
    view.read_exact(&mut player_data).await.unwrap();
    assert_eq!(&player_data[8..12], &VIEW_CMD_PLAYER_DATA.to_le_bytes());
    data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
        .await
        .unwrap();
    let mut char_list = [0u8; IXFF_HEADER_SIZE];
    data.read_exact(&mut char_list).await.unwrap();
    assert_eq!(char_list[0], DATA_CMD_CHAR_LIST);
    assert_eq!(&char_list[12..28], &STATUS_VALUE);
    data.write_all(&charlist_packet(1)).await.unwrap();
    view.write_all(&chr_info2_packet(&[slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)]))
        .await
        .unwrap();
    let mut world_list = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
    view.read_exact(&mut world_list).await.unwrap();
    assert_eq!(&world_list[8..12], &VIEW_CMD_WORLD_LIST.to_le_bytes());
    view.write_all(&world_list_packet()).await.unwrap();
}

#[tokio::test]
async fn the_lobby_status_answers_after_the_lobby_connect_and_before_the_0x26() {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    )
    .with_file_sum(Some(0x74F0_058F));
    let (mut auth, bodies) = playonline_auth();

    let server = async {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        serve_playonline_sign_in(&mut view, &mut data).await;
        (view, data)
    };
    let (opened, ()) = tokio::join!(client.open(&auth), async {
        server.await;
    });
    let handle = opened.unwrap();
    assert_eq!(handle.chars().len(), 1);
    auth.resolve_playonline();
    assert_eq!(auth.session_hash, STATUS_VALUE);
    assert_eq!(auth.auth_code, LobbyAuthCode(ffxi_auth_code()));
    let seen = bodies.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(&seen[0][0x10..0x1A], &[0, 0, 0, 1, 1, 0, 1, 0, 1, 1]);
    assert!(seen[1].is_empty());
}

/// The content list requests among the bodies: the ones with no body.
fn content_lists(bodies: &std::sync::Mutex<Vec<Vec<u8>>>) -> usize {
    bodies
        .lock()
        .unwrap()
        .iter()
        .filter(|b| b.is_empty())
        .count()
}

#[tokio::test]
async fn only_a_created_character_reloads_the_content_list() {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    )
    .with_file_sum(Some(0x74F0_058F));
    let (auth, bodies) = playonline_auth();
    let spec = |name: &str| CharCreateSpec {
        name: name.to_owned(),
        race: 1,
        job: 1,
        nation: 0,
        size: 0,
        face: 0,
        world_name: ROSTER_WORLD.to_owned(),
        gold_world_pass: String::new(),
        skip_intro_cs: 0,
    };

    let server_bodies = Arc::clone(&bodies);
    let server = tokio::spawn(async move {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        serve_playonline_sign_in(&mut view, &mut data).await;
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
        let mut char_list = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut char_list).await.unwrap();
        // The reload has ended before the character list request.
        assert_eq!(content_lists(&server_bodies), 2);
        let grown = vec![slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME), slot(7, "Newname")];
        data.write_all(&charlist_packet(2)).await.unwrap();
        view.write_all(&chr_info2_packet(&grown)).await.unwrap();
    });

    let handle = client.open(&auth).await.unwrap();
    assert_eq!(content_lists(&bodies), 1, "the sign-in load");
    let handle = match handle
        .create_character(&auth, &spec("Taken"))
        .await
        .unwrap()
    {
        CharCreateOutcome::NameRefused { handle, .. } => handle,
        CharCreateOutcome::Created(_) => panic!("the taken name must be refused"),
    };
    assert_eq!(content_lists(&bodies), 1);
    match handle
        .create_character(&auth, &spec("Newname"))
        .await
        .unwrap()
    {
        CharCreateOutcome::Created(handle) => assert_eq!(handle.chars().len(), 2),
        CharCreateOutcome::NameRefused { .. } => panic!("the second name must register"),
    }
    assert_eq!(content_lists(&bodies), 2);
    server.await.unwrap();
}

#[tokio::test]
async fn an_accepted_rename_and_a_delete_each_reload_the_content_list() {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    )
    .with_file_sum(Some(0x74F0_058F));
    let (auth, bodies) = playonline_auth();

    let server_bodies = Arc::clone(&bodies);
    let server = tokio::spawn(async move {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        serve_playonline_sign_in(&mut view, &mut data).await;
        let mut rename = [0u8; RENAME_PACKET_SIZE as usize];
        view.read_exact(&mut rename).await.unwrap();
        view.write_all(&view_error_packet(lobby_error::CHARACTER_NAME_UNAVAILABLE))
            .await
            .unwrap();
        view.read_exact(&mut rename).await.unwrap();
        view.write_all(&view_ok_packet()).await.unwrap();
        // The reload has ended before the 0x1F.
        let mut first = [0u8; 1];
        view.peek(&mut first).await.unwrap();
        assert_eq!(content_lists(&server_bodies), 2);
        serve_list_again(&mut view, &mut data, &[slot(ROSTER_CHAR_ID, "Newname")]).await;
        let mut delete = [0u8; DELETE_CHAR_PACKET_SIZE as usize];
        view.read_exact(&mut delete).await.unwrap();
        view.write_all(&view_ok_packet()).await.unwrap();
        let mut char_list = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut char_list).await.unwrap();
        // The reload has ended before the character list request.
        assert_eq!(content_lists(&server_bodies), 3);
        data.write_all(&charlist_packet(1)).await.unwrap();
        view.write_all(&chr_info2_packet(&[slot(7, "Other")]))
            .await
            .unwrap();
        (view, data)
    });

    let handle = client.open(&auth).await.unwrap();
    assert_eq!(content_lists(&bodies), 1, "the sign-in load");
    let handle = match handle
        .rename_character(&auth, ROSTER_CHAR_ID, "Taken")
        .await
        .unwrap()
    {
        RenameOutcome::Refused { handle, .. } => handle,
        RenameOutcome::Renamed(_) => panic!("the taken name must be refused"),
    };
    assert_eq!(content_lists(&bodies), 1);
    let handle = match handle
        .rename_character(&auth, ROSTER_CHAR_ID, "Newname")
        .await
        .unwrap()
    {
        RenameOutcome::Renamed(handle) => handle,
        RenameOutcome::Refused { .. } => panic!("the second name must be accepted"),
    };
    assert_eq!(content_lists(&bodies), 2);
    let outcome = handle
        .delete_character(&auth, ROSTER_CHAR_ID)
        .await
        .unwrap();
    assert!(matches!(outcome, DeleteOutcome::Deleted(_)));
    assert_eq!(content_lists(&bodies), 3);
    server.await.unwrap();
}

/// A refused delete keeps the character, sends no reload and no list request,
/// and leaves the view stream and the lobby key in step for the next delete.
#[tokio::test]
async fn a_refused_delete_keeps_the_character_and_the_handle() {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    )
    .with_file_sum(Some(0x74F0_058F));
    let (auth, bodies) = playonline_auth();

    let server = tokio::spawn(async move {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        serve_playonline_sign_in(&mut view, &mut data).await;
        let mut delete = [0u8; DELETE_CHAR_PACKET_SIZE as usize];
        view.read_exact(&mut delete).await.unwrap();
        view.write_all(&view_error_packet(
            lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER,
        ))
        .await
        .unwrap();
        view.read_exact(&mut delete).await.unwrap();
        view.write_all(&view_ok_packet()).await.unwrap();
        let mut char_list = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut char_list).await.unwrap();
        data.write_all(&charlist_packet(1)).await.unwrap();
        view.write_all(&chr_info2_packet(&[slot(7, "Other")]))
            .await
            .unwrap();
        (view, data)
    });

    let handle = client.open(&auth).await.unwrap();
    let handle = match handle
        .delete_character(&auth, ROSTER_CHAR_ID)
        .await
        .unwrap()
    {
        DeleteOutcome::Refused { handle, refusal } => {
            assert_eq!(refusal.code, lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER);
            handle
        }
        DeleteOutcome::Deleted(_) => panic!("the server refused the delete"),
    };
    assert_eq!(handle.chars()[0].char_id, ROSTER_CHAR_ID);
    assert_eq!(content_lists(&bodies), 1, "only the sign-in load");
    match handle
        .delete_character(&auth, ROSTER_CHAR_ID)
        .await
        .unwrap()
    {
        DeleteOutcome::Deleted(handle) => assert_eq!(handle.chars()[0].char_id, 7),
        DeleteOutcome::Refused { .. } => panic!("the second delete must be accepted"),
    }
    server.await.unwrap();
}

#[tokio::test]
async fn a_refused_registration_sends_no_content_list() {
    let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = LobbyClient::new(
        "127.0.0.1",
        data.local_addr().unwrap().port(),
        view.local_addr().unwrap().port(),
    )
    .with_file_sum(Some(0x74F0_058F));
    let (auth, bodies) = playonline_auth();
    let spec = CharCreateSpec {
        name: "Newname".to_owned(),
        race: 1,
        job: 1,
        nation: 0,
        size: 0,
        face: 0,
        world_name: ROSTER_WORLD.to_owned(),
        gold_world_pass: String::new(),
        skip_intro_cs: 0,
    };

    let server = tokio::spawn(async move {
        let (mut view, _) = view.accept().await.unwrap();
        let (mut data, _) = data.accept().await.unwrap();
        serve_playonline_sign_in(&mut view, &mut data).await;
        let mut check = [0u8; NAME_CHECK_PACKET_SIZE as usize];
        view.read_exact(&mut check).await.unwrap();
        view.write_all(&view_ok_packet()).await.unwrap();
        let mut register = [0u8; REGISTER_CHAR_PACKET_SIZE as usize];
        view.read_exact(&mut register).await.unwrap();
        view.write_all(&view_error_packet(lobby_error::CHARACTER_NAME_UNAVAILABLE))
            .await
            .unwrap();
        (view, data)
    });

    let handle = client.open(&auth).await.unwrap();
    assert!(handle.create_character(&auth, &spec).await.is_err());
    assert_eq!(content_lists(&bodies), 1, "only the sign-in load");
    server.await.unwrap();
}

fn ffxi_auth_code() -> [u8; LOBBY_AUTH_CODE_LEN] {
    let addr20 = [0u8; ffxi_pol::chat::POL_ADDRESS_LEN];
    let (_, auth_code) = ffxi_pol::authcode::assemble_session(
        &[0x33u8; 0x1c],
        &ffxi_pol::authcode::AssemblyInputs {
            addr20: &addr20,
            clock: 0x5FED_C0DE,
            chat_key: STATUS_KEY,
            host: 7,
        },
    );
    auth_code
}
