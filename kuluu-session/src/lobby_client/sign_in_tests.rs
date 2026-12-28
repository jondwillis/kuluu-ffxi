//! The server's side of a sign-in for the lobby tests, and the order of the
//! client's requests in it.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::tests::{
    charlist_packet, chr_info2_packet, key_packet, slot, view_error_packet, FAKE_EXCODE_SERVER,
    ROSTER_CHAR_ID, ROSTER_CHAR_NAME, ROSTER_WORLD, SESSION_HASH,
};
use super::*;
use crate::auth_client::LobbyAuthCode;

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
