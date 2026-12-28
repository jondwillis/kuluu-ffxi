//! The 0x1F request of a sign-in and its retry on a new data connection.

use super::*;

/// The 0xFE and the 0x1F use different connections, so the server can read the
/// 0x1F first and refuse it. A refusal leaves the view connection usable.
const HELLO_RETRY_WAIT: std::time::Duration = std::time::Duration::from_millis(150);
const HELLO_RETRIES: u32 = 20;

/// Sends the 0x1F, which has the server ask for the 0xA1 on the data
/// connection, and waits for that 0x01.
pub(super) async fn request_player_data(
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
