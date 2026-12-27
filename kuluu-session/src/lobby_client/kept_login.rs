//! The sign-in a select keeps, and the return to the character list on it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::net::TcpStream;

use super::{DataConnection, LobbyClient, LobbyHandle};
use crate::auth_client::AuthSession;

/// A sign-in held across the map session, so that the return to the character
/// list needs no second one (docs/logout-session-hash-paired-implement-084c-w708-20261226.json).
/// LandSandBoat ties the session to the open data connection. No `Debug`: the
/// session hash is a credential.
struct KeptLogin {
    /// The name the sign-in was made with.
    account: String,
    auth: AuthSession,
    data: TcpStream,
}

/// The one kept sign-in of a [`LobbyClient`], shared with its handles. It ends
/// with the client (quit or another server), [`LobbyClient::forget_login`], or
/// the next [`LobbyClient::resume`].
#[derive(Clone, Default)]
pub(super) struct KeptSlot(Arc<Mutex<Option<KeptLogin>>>);

impl KeptSlot {
    fn lock(&self) -> MutexGuard<'_, Option<KeptLogin>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn put(&self, account: String, auth: AuthSession, data: TcpStream) {
        *self.lock() = Some(KeptLogin {
            account,
            auth,
            data,
        });
    }

    fn take(&self) -> Option<KeptLogin> {
        self.lock().take()
    }
}

impl LobbyHandle {
    /// Keeps this sign-in and its data connection with the [`LobbyClient`] when
    /// a select succeeds, for [`LobbyClient::resume`] by the same `account`.
    /// Without this call the select drops both. A PlayOnline sign-in is never
    /// kept: whether its authCode can be used twice is unverified.
    pub fn keep_login(&mut self, account: &str) {
        if !self.auth.is_playonline() {
            self.keep_for = Some(account.to_owned());
        }
    }
}

impl LobbyClient {
    /// Opens the character list again on the sign-in [`LobbyHandle::keep_login`]
    /// kept for `account`: the same session hash and data connection, and a new
    /// view connection. `None` when nothing is kept for `account` or the server
    /// no longer honours it; the caller then signs in once. The kept sign-in is
    /// used up either way, and one of another account is dropped.
    pub async fn resume(&self, account: &str) -> Option<(AuthSession, LobbyHandle)> {
        let kept = self.kept.take();
        let KeptLogin {
            account: owner,
            auth,
            data,
        } = kept?;
        if owner != account {
            return None;
        }
        let reopened = async {
            let view = self.connect(self.view_port).await?;
            self.log_in(&auth, view, data, DataConnection::Kept).await
        }
        .await;
        match reopened {
            Ok(mut handle) => {
                handle.keep_login(account);
                Some((auth, handle))
            }
            Err(error) => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "lobby: the kept sign-in was not accepted"
                );
                None
            }
        }
    }

    /// Closes the kept data connection and drops its sign-in.
    pub fn forget_login(&self) {
        self.kept.take();
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::super::tests::{
        charlist_packet, chr_info2_packet, key_packet, next_login_packet, slot, view_error_packet,
        DATA_ACK_SELECT, EXPECTED_MAP_SEED, FAKE_EXCODE_SERVER, KEY3, ROSTER_CHAR_ID,
        ROSTER_CHAR_NAME, SESSION_HASH,
    };
    use super::super::*;
    use crate::auth_client::LobbyAuthCode;

    const ACCOUNT: &str = "first";
    const OTHER_ACCOUNT: &str = "second";
    /// The 0x1F adds one step to the key counter the map seed ends in.
    const EXPECTED_KEPT_MAP_SEED_COUNTER: u8 = EXPECTED_MAP_SEED[16] + 1;

    fn kept_auth() -> AuthSession {
        AuthSession {
            account_id: 42,
            session_hash: SESSION_HASH,
            auth_code: LobbyAuthCode::NONE,
        }
    }

    /// The server's side of one character list and select, from the 0x26 on.
    /// A kept data connection is asked for its 0xA1 through the 0x1F.
    async fn serve_entry(view: &TcpListener, data: &mut TcpStream, kept: bool) {
        let (mut view, _) = view.accept().await.unwrap();
        let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
        view.read_exact(&mut login).await.unwrap();
        view.write_all(&key_packet(FAKE_EXCODE_SERVER))
            .await
            .unwrap();
        if kept {
            let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
            view.read_exact(&mut request).await.unwrap();
            assert_eq!(&request[8..12], &VIEW_CMD_PLAYER_DATA.to_le_bytes());
            assert_eq!(&request[12..28], &SESSION_HASH);
            data.write_all(&[DATA_REQ_CHAR_LIST, 0, 0, 0, 0])
                .await
                .unwrap();
        }
        let mut char_list_request = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut char_list_request).await.unwrap();
        assert_eq!(char_list_request[0], DATA_CMD_CHAR_LIST);
        assert_eq!(&char_list_request[12..28], &SESSION_HASH);
        data.write_all(&charlist_packet(1)).await.unwrap();
        view.write_all(&chr_info2_packet(&[slot(ROSTER_CHAR_ID, ROSTER_CHAR_NAME)]))
            .await
            .unwrap();

        let mut select = [0u8; VIEW_SELECT_PACKET_SIZE as usize];
        view.read_exact(&mut select).await.unwrap();
        data.write_all(&DATA_ACK_SELECT).await.unwrap();
        let mut handoff = [0u8; IXFF_HEADER_SIZE];
        data.read_exact(&mut handoff).await.unwrap();
        assert_eq!(
            handoff[17],
            if kept {
                EXPECTED_KEPT_MAP_SEED_COUNTER
            } else {
                EXPECTED_MAP_SEED[16]
            }
        );
        view.write_all(&next_login_packet(ROSTER_CHAR_ID, ROSTER_CHAR_NAME))
            .await
            .unwrap();
    }

    /// Whether the client closed `stream`.
    async fn is_closed(stream: &mut TcpStream) -> bool {
        let mut byte = [0u8; 1];
        matches!(stream.read(&mut byte).await, Ok(0) | Err(_))
    }

    async fn loopback_lobby() -> (TcpListener, TcpListener, LobbyClient) {
        let view = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let data = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = LobbyClient::new(
            "127.0.0.1",
            data.local_addr().unwrap().port(),
            view.local_addr().unwrap().port(),
        );
        (view, data, client)
    }

    /// Signs in, selects the character and returns the server's end of the data
    /// connection. `keep` is the account the client keeps the sign-in for.
    async fn first_entry(
        view: &TcpListener,
        data: &TcpListener,
        client: &LobbyClient,
        keep: Option<&str>,
    ) -> TcpStream {
        let server = async {
            let (mut data, _) = data.accept().await.unwrap();
            serve_entry(view, &mut data, false).await;
            data
        };
        let client = async {
            let mut handle = client.open(&kept_auth()).await.unwrap();
            if let Some(account) = keep {
                handle.keep_login(account);
            }
            handle.select_by_id(ROSTER_CHAR_ID, KEY3).await.unwrap();
        };
        tokio::join!(server, client).0
    }

    #[tokio::test]
    async fn a_sign_in_passes_its_steps_in_order_and_ends_on_the_server_data() {
        let (view, data, client) = loopback_lobby().await;
        let steps = client.sign_in_steps();
        assert_eq!(*steps.borrow(), SignInStep::Connection);
        let _server_data = first_entry(&view, &data, &client, None).await;
        assert_eq!(*steps.borrow(), SignInStep::ServerData);
        client.restart_sign_in_steps();
        assert_eq!(*steps.borrow(), SignInStep::Connection);
    }

    #[tokio::test]
    async fn two_returns_to_the_character_list_use_one_sign_in_and_data_connection() {
        let (view, data, client) = loopback_lobby().await;
        let mut server_data = first_entry(&view, &data, &client, Some(ACCOUNT)).await;

        for _ in 0..2 {
            let again = async {
                let (auth, handle) = client.resume(ACCOUNT).await.expect("kept sign-in");
                assert_eq!(auth.session_hash, SESSION_HASH);
                assert_eq!(handle.chars().len(), 1);
                handle.select_by_id(ROSTER_CHAR_ID, KEY3).await.unwrap();
            };
            tokio::join!(serve_entry(&view, &mut server_data, true), again);
        }

        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), data.accept())
                .await
                .is_err(),
            "no second data connection"
        );
    }

    #[tokio::test]
    async fn a_data_connection_the_server_dropped_is_not_resumed() {
        let (view, data, client) = loopback_lobby().await;
        let server_data = first_entry(&view, &data, &client, Some(ACCOUNT)).await;
        drop(server_data);

        let server = async {
            let (mut view, _) = view.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            view.write_all(&key_packet(FAKE_EXCODE_SERVER))
                .await
                .unwrap();
            let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
            view.read_exact(&mut request).await.unwrap();
            assert!(is_closed(&mut view).await);
        };
        let (_, resumed) = tokio::join!(server, client.resume(ACCOUNT));
        assert!(resumed.is_none());
        assert!(client.resume(ACCOUNT).await.is_none(), "used up");
    }

    #[tokio::test]
    async fn a_silent_data_connection_gives_up_the_resume_early() {
        let (view, data, client) = loopback_lobby().await;
        let _silent = first_entry(&view, &data, &client, Some(ACCOUNT)).await;

        let server = async {
            let (mut view, _) = view.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            view.write_all(&key_packet(FAKE_EXCODE_SERVER))
                .await
                .unwrap();
            let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
            view.read_exact(&mut request).await.unwrap();
            assert!(is_closed(&mut view).await);
        };
        let resumed = async {
            tokio::time::timeout(LOBBY_IO_TIMEOUT / 2, client.resume(ACCOUNT))
                .await
                .expect("the resume ends before the lobby limit")
        };
        let (_, resumed) = tokio::join!(server, resumed);
        assert!(resumed.is_none());
    }

    #[tokio::test]
    async fn a_server_without_the_session_refuses_the_resume_at_once() {
        let (view, data, client) = loopback_lobby().await;
        let mut server_data = first_entry(&view, &data, &client, Some(ACCOUNT)).await;

        let server = async {
            let (mut view, _) = view.accept().await.unwrap();
            let mut login = [0u8; LOBBY_LOGIN_PACKET_SIZE];
            view.read_exact(&mut login).await.unwrap();
            view.write_all(&key_packet(FAKE_EXCODE_SERVER))
                .await
                .unwrap();
            let mut request = [0u8; WORLD_LIST_REQUEST_SIZE as usize];
            view.read_exact(&mut request).await.unwrap();
            view.write_all(&view_error_packet(
                lobby_error::COULD_NOT_CONNECT_TO_LOBBY_SERVER,
            ))
            .await
            .unwrap();
            assert!(is_closed(&mut server_data).await);
        };
        let (_, resumed) = tokio::join!(server, client.resume(ACCOUNT));
        assert!(resumed.is_none());
    }

    #[tokio::test]
    async fn another_account_or_no_kept_sign_in_closes_the_data_connection() {
        let (view, data, client) = loopback_lobby().await;

        let mut server_data = first_entry(&view, &data, &client, Some(ACCOUNT)).await;
        assert!(client.resume(OTHER_ACCOUNT).await.is_none());
        assert!(is_closed(&mut server_data).await);
        assert!(client.resume(ACCOUNT).await.is_none());

        let mut server_data = first_entry(&view, &data, &client, Some(ACCOUNT)).await;
        client.forget_login();
        assert!(is_closed(&mut server_data).await);
        assert!(client.resume(ACCOUNT).await.is_none());

        let mut server_data = first_entry(&view, &data, &client, None).await;
        assert!(is_closed(&mut server_data).await);
    }
}
