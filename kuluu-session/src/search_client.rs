//! Auction House, party-list and player queries against the search server: one TCP connection per
//! request (vendor/server/src/search/search_application.cpp SearchApplication accepts, handles, closes),
//! frames encoded/decrypted by [`ffxi_proto::search::SearchCrypto`].

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use ffxi_proto::search::{
    self, AhHistory, AhListing, PlayerComment, PlayerSearchPage, PlayerSearchRequest, SearchCrypto,
    SearchPlayer,
};

/// vendor/server/settings/default/network.lua SEARCH_PORT.
pub const SEARCH_PORT: u16 = 54002;

/// Where the session sends search-server requests. The host is the server
/// address (`session::Config::server`); the port follows the server's
/// configuration, since a containerized trial can expose it elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEndpoint {
    pub host: String,
    pub port: u16,
}

pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);
/// The reference still printed a search comment that came 20 s after its request
/// (docs/stage47-checks-implement-d433-w321-20261228.json). Its own limit was not reached.
const COMMENT_TIMEOUT: Duration = Duration::from_secs(30);

// The server only echoes the client key back (SearchHandler::encrypt); any
// nonzero value works, and a process-wide counter keeps concurrent
// connections' key splices distinct without any time-derived entropy. The key
// is per CONNECTION, not per request: SearchHandler::key evolves in place, and
// a second request that splices a different key makes the server's response
// undecryptable (server contract, observed against a private server
// 2026-08-05; untracked note auction-house.md).
static NEXT_CLIENT_KEY: AtomicU32 = AtomicU32::new(1);

fn next_client_key() -> u32 {
    loop {
        let key = NEXT_CLIENT_KEY.fetch_add(1, Ordering::Relaxed);
        if key != 0 {
            return key;
        }
    }
}

/// A full category catalog: every [`search::AhListPage`] of one TCP_AH_REQUEST
/// merged in server order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AhCatalog {
    pub total: u16,
    pub listings: Vec<AhListing>,
}

pub async fn ah_list(endpoint: &SearchEndpoint, category: u8, sorts: &[u32]) -> Result<AhCatalog> {
    tokio::time::timeout(SEARCH_TIMEOUT, ah_list_inner(endpoint, category, sorts))
        .await
        .context("AH list request timed out")?
}

async fn ah_list_inner(
    endpoint: &SearchEndpoint,
    category: u8,
    sorts: &[u32],
) -> Result<AhCatalog> {
    let mut stream = connect(endpoint).await?;
    drain_ah_list(&mut stream, category, sorts, next_client_key()).await
}

/// Drive one catalog request to its final page over an already-connected
/// search socket.
async fn drain_ah_list<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    category: u8,
    sorts: &[u32],
    client_key: u32,
) -> Result<AhCatalog> {
    let mut crypto = SearchCrypto::new();
    stream
        .write_all(&crypto.encode_ah_list_request(category, sorts, client_key))
        .await
        .context("sending AH list request")?;

    let mut listings = Vec::new();
    let total = loop {
        let frame = read_frame(stream).await?;
        let body = crypto.decrypt_response(&frame)?;
        let page = search::parse_ah_list(&body)?;
        listings.extend(page.listings);
        if page.is_final {
            break page.total_count;
        }
        // Retail pulls the catalog a page at a time (unverified). LSB queues every page up
        // front (search_handler.cpp HandleAuctionHouseRequest), so its surplus
        // re-dump lands behind the pages we are still reading and is dropped
        // when we close; a server that pages on demand sends nothing at all
        // until this goes out.
        stream
            .write_all(&crypto.encode_ah_list_more_request(category, sorts, client_key))
            .await
            .context("requesting the next AH list page")?;
    };
    Ok(AhCatalog { total, listings })
}

pub async fn ah_history(endpoint: &SearchEndpoint, item_id: u16, stack: bool) -> Result<AhHistory> {
    tokio::time::timeout(SEARCH_TIMEOUT, ah_history_inner(endpoint, item_id, stack))
        .await
        .context("AH history request timed out")?
}

async fn ah_history_inner(
    endpoint: &SearchEndpoint,
    item_id: u16,
    stack: bool,
) -> Result<AhHistory> {
    let mut crypto = SearchCrypto::new();
    let request = crypto.encode_ah_history_request(item_id, stack, next_client_key());
    let mut stream = connect(endpoint).await?;
    stream
        .write_all(&request)
        .await
        .context("sending AH history request")?;

    let frame = read_frame(&mut stream).await?;
    let body = crypto.decrypt_response(&frame)?;
    Ok(search::parse_ah_history(&body)?)
}

/// The players of party `party_id` (from s2c 0x0E1), in server order: the
/// TCP_GROUP_LIST query behind Party > Member List.
pub async fn party_list(endpoint: &SearchEndpoint, party_id: u32) -> Result<Vec<SearchPlayer>> {
    tokio::time::timeout(SEARCH_TIMEOUT, async {
        let mut stream = connect(endpoint).await?;
        let key = next_client_key();
        query_party_list(&mut stream, party_id, key, key).await
    })
    .await
    .context("party list request timed out")?
}

/// One TCP_GROUP_LIST round trip. The server sends one frame for a party
/// (LSB `SearchHandler::HandleGroupListRequest`).
async fn query_party_list<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    party_id: u32,
    client_key: u32,
    seed: u32,
) -> Result<Vec<SearchPlayer>> {
    let mut crypto = SearchCrypto::new();
    let request = crypto.encode_group_list_request_seeded(party_id, client_key, seed);
    stream
        .write_all(&request)
        .await
        .context("sending party list request")?;
    let frame = read_frame(stream).await?;
    let body = crypto.decrypt_response(&frame)?;
    Ok(search::parse_group_list(&body)?.players)
}

/// The members of linkshell `shell_id` in server order: the TCP_GROUP_LIST
/// query behind Link List. The server can split a long roster over several
/// frames; this returns once the final frame arrived.
pub async fn linkshell_roster(
    endpoint: &SearchEndpoint,
    shell_id: u32,
) -> Result<Vec<SearchPlayer>> {
    tokio::time::timeout(SEARCH_TIMEOUT, async {
        let mut stream = connect(endpoint).await?;
        let key = next_client_key();
        query_linkshell_roster(&mut stream, shell_id, key, key).await
    })
    .await
    .context("linkshell roster request timed out")?
}

async fn query_linkshell_roster<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    shell_id: u32,
    client_key: u32,
    seed: u32,
) -> Result<Vec<SearchPlayer>> {
    let mut crypto = SearchCrypto::new();
    let request = crypto.encode_linkshell_list_request_seeded(shell_id, client_key, seed);
    stream
        .write_all(&request)
        .await
        .context("sending linkshell roster request")?;
    let mut players = Vec::new();
    loop {
        let frame = read_frame(stream).await?;
        let body = crypto.decrypt_response(&frame)?;
        let page = search::parse_player_list_frame(&body)?;
        players.extend(page.players);
        if page.is_final {
            return Ok(players);
        }
    }
}

/// One player search on a fresh connection, as the reference opens one for
/// each command.
pub async fn player_search(
    endpoint: &SearchEndpoint,
    request: PlayerSearchRequest,
) -> Result<PlayerSearchPage> {
    tokio::time::timeout(SEARCH_TIMEOUT, async {
        let mut stream = connect(endpoint).await?;
        let key = next_client_key();
        query_player_search(&mut stream, request, key, key).await
    })
    .await
    .context("player search timed out")?
}

/// The characters with the given ids (TCP_ID_LIST), on a fresh connection.
pub async fn id_list(endpoint: &SearchEndpoint, ids: &[u32]) -> Result<PlayerSearchPage> {
    tokio::time::timeout(SEARCH_TIMEOUT, async {
        let mut stream = connect(endpoint).await?;
        let mut crypto = SearchCrypto::new();
        stream
            .write_all(&crypto.encode_id_list_request(ids, next_client_key()))
            .await
            .context("sending id list request")?;
        let answer = read_frame(&mut stream).await?;
        let body = crypto.decrypt_response(&answer)?;
        Ok(search::parse_player_search(&body)?)
    })
    .await
    .context("id list search timed out")?
}

/// The search comment of the player `id`, on a fresh connection.
pub async fn player_comment(endpoint: &SearchEndpoint, id: u32) -> Result<PlayerComment> {
    tokio::time::timeout(COMMENT_TIMEOUT, async {
        let mut stream = connect(endpoint).await?;
        let mut crypto = SearchCrypto::new();
        stream
            .write_all(&crypto.encode_player_comment_request(id, next_client_key()))
            .await
            .context("sending search comment request")?;
        let answer = read_frame(&mut stream).await?;
        let body = crypto.decrypt_response(&answer)?;
        Ok(search::parse_player_comment(&body)?)
    })
    .await
    .context("search comment request timed out")?
}

/// One player search round trip. The server queues every frame of a long
/// answer at once (LSB `SearchHandler::SendPlayersList`), so the frames after
/// the first are read without another request.
async fn query_player_search<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    request: PlayerSearchRequest,
    client_key: u32,
    seed: u32,
) -> Result<PlayerSearchPage> {
    let mut crypto = SearchCrypto::new();
    let frame = crypto.encode_player_search_request_seeded(request, client_key, seed);
    stream
        .write_all(&frame)
        .await
        .context("sending player search request")?;
    let mut found: Option<PlayerSearchPage> = None;
    loop {
        let answer = read_frame(stream).await?;
        let body = crypto.decrypt_response(&answer)?;
        let mut page = search::parse_player_search(&body)?;
        let last = page.is_final || page.players.is_empty();
        if let Some(mut earlier) = found.take() {
            earlier.players.append(&mut page.players);
            page.players = earlier.players;
        }
        if last {
            return Ok(page);
        }
        found = Some(page);
    }
}

async fn connect(endpoint: &SearchEndpoint) -> Result<TcpStream> {
    let SearchEndpoint { host, port } = endpoint;
    TcpStream::connect((host.as_str(), *port))
        .await
        .with_context(|| format!("connecting to search server {host}:{port}"))
}

async fn read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> Result<Vec<u8>> {
    let mut len_bytes = [0u8; size_of::<u16>()];
    stream
        .read_exact(&mut len_bytes)
        .await
        .context("reading search frame length")?;
    let len = u16::from_le_bytes(len_bytes) as usize;
    if len < search::MIN_FRAME_LEN {
        bail!(
            "search frame length {len} below minimum {}",
            search::MIN_FRAME_LEN
        );
    }
    let mut frame = vec![0u8; len];
    frame[..len_bytes.len()].copy_from_slice(&len_bytes);
    stream
        .read_exact(&mut frame[len_bytes.len()..])
        .await
        .context("reading search frame body")?;
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ffxi_proto::search::{
        AH_LIST_ITEMS_OFFSET, AH_LIST_ITEMS_PER_PACKET, AH_LIST_ITEM_SIZE, AH_LIST_RESPONSE_TYPE,
        AH_LIST_TOTAL_COUNT_OFFSET, RESPONSE_BODY_SIZE_OFFSET, RESPONSE_FINAL_FLAG,
        RESPONSE_FLAGS_OFFSET, RESPONSE_TYPE_OFFSET, SEARCH_BASE_KEY, TCP_AH_REQUEST,
        TCP_AH_REQUEST_MORE,
    };
    use ffxi_proto::{blowfish, md5};

    /// Independent reimplementation of SearchHandler::decrypt/encrypt
    /// (vendor/server/src/search/search_handler.cpp SearchHandler::decrypt) plus
    /// CAHItemsListPacket (packets/auction_list.cpp), so the paging loop is
    /// checked against the server algorithm rather than against our own codec.
    struct FakeSearchServer {
        key: [u8; 24],
    }

    impl FakeSearchServer {
        fn new() -> Self {
            Self {
                key: SEARCH_BASE_KEY,
            }
        }

        fn cipher(&self, frame: &mut [u8], key_bytes: usize, decrypt: bool) {
            let state = blowfish::State::new(&md5::md5(&self.key[..key_bytes]));
            let mut words = (frame.len() - 12) / 4;
            words -= words % 2;
            for i in (0..words).step_by(2) {
                let (a, b) = (4 * (i + 2), 4 * (i + 3));
                let mut xl = u32::from_le_bytes(frame[a..a + 4].try_into().unwrap());
                let mut xr = u32::from_le_bytes(frame[b..b + 4].try_into().unwrap());
                if decrypt {
                    blowfish::decipher(&mut xl, &mut xr, &state.p, &state.s);
                } else {
                    blowfish::encipher(&mut xl, &mut xr, &state.p, &state.s);
                }
                frame[a..a + 4].copy_from_slice(&xl.to_le_bytes());
                frame[b..b + 4].copy_from_slice(&xr.to_le_bytes());
            }
        }

        /// Returns the decrypted request's type byte, panicking if the MD5
        /// integrity check the server enforces (validatePacket) fails.
        fn accept(&mut self, frame: &mut [u8]) -> u8 {
            let len = frame.len();
            self.key[16..20].copy_from_slice(&frame[len - 4..]);
            self.cipher(frame, 20, true);
            self.key[20..24].copy_from_slice(&frame[len - 0x18..len - 0x18 + 4]);
            assert_eq!(
                md5::md5(&frame[8..len - 0x14]),
                frame[len - 0x14..len - 0x14 + 16],
                "server-side request hash"
            );
            frame[0x0B]
        }

        fn page(&self, total: u16, offset: usize) -> Vec<u8> {
            let rows = (total as usize - offset).min(AH_LIST_ITEMS_PER_PACKET);
            let body_size = AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * rows;
            let mut frame = vec![0u8; body_size + 28];
            frame[RESPONSE_TYPE_OFFSET] = AH_LIST_RESPONSE_TYPE;
            frame[RESPONSE_BODY_SIZE_OFFSET..][..2]
                .copy_from_slice(&(body_size as u16).to_le_bytes());
            frame[AH_LIST_TOTAL_COUNT_OFFSET..][..2].copy_from_slice(&total.to_le_bytes());
            if total as usize - offset <= AH_LIST_ITEMS_PER_PACKET {
                frame[RESPONSE_FLAGS_OFFSET] = RESPONSE_FINAL_FLAG;
            }
            for row in 0..rows {
                let off = AH_LIST_ITEMS_OFFSET + AH_LIST_ITEM_SIZE * row;
                let item_id = (offset + row) as u16 + 1;
                frame[off..off + 2].copy_from_slice(&item_id.to_le_bytes());
            }
            self.seal(frame)
        }

        /// Hashes, encrypts and keys a plain frame as the server sends it.
        fn seal(&self, mut frame: Vec<u8>) -> Vec<u8> {
            let len = frame.len();
            frame[0..2].copy_from_slice(&(len as u16).to_le_bytes());
            frame[4..8].copy_from_slice(&ffxi_proto::search::MAGIC_IXFF.to_le_bytes());
            let hash = md5::md5(&frame[8..len - 0x18 - 0x04 + 8]);
            frame[len - 0x14..len - 0x14 + 16].copy_from_slice(&hash);
            self.cipher(&mut frame, 24, false);
            frame[len - 4..].copy_from_slice(&self.key[16..20]);
            frame
        }
    }

    async fn read_request<R: AsyncRead + Unpin>(stream: &mut R) -> Vec<u8> {
        read_frame(stream).await.expect("request frame")
    }

    /// The bug behind "AH browse: AH list request timed out": a server that
    /// pages on demand sends page 0 and then waits. Every later page must be
    /// pulled with TCP_AH_REQUEST_MORE under the connection's original key.
    #[tokio::test]
    async fn multi_page_catalog_pulls_each_page_with_a_more_request() {
        const TOTAL: u16 = 45;
        const CLIENT_KEY: u32 = 0xDEAD_BEEF;
        let (client, mut server) = tokio::io::duplex(4096);

        let serve = tokio::spawn(async move {
            let mut lsb = FakeSearchServer::new();
            let mut types = Vec::new();
            let mut offset = 0;
            loop {
                let mut req = read_request(&mut server).await;
                types.push(lsb.accept(&mut req));
                server.write_all(&lsb.page(TOTAL, offset)).await.unwrap();
                offset += AH_LIST_ITEMS_PER_PACKET;
                if offset >= TOTAL as usize {
                    break;
                }
            }
            types
        });

        let mut client = client;
        let catalog = drain_ah_list(&mut client, 18, &[], CLIENT_KEY)
            .await
            .expect("multi-page catalog");
        let types = serve.await.unwrap();

        assert_eq!(catalog.total, TOTAL);
        assert_eq!(
            catalog.listings.len(),
            TOTAL as usize,
            "every page merged, not just the first"
        );
        assert_eq!(catalog.listings[0].item_id, 1);
        assert_eq!(catalog.listings[TOTAL as usize - 1].item_id, TOTAL);
        assert_eq!(
            types,
            vec![TCP_AH_REQUEST, TCP_AH_REQUEST_MORE, TCP_AH_REQUEST_MORE],
            "one initial request then a MORE per follow-up page"
        );
    }

    /// A single-page catalog must not ask for more — the final flag ends it.
    #[tokio::test]
    async fn final_first_page_sends_no_more_request() {
        let (mut client, mut server) = tokio::io::duplex(4096);

        let serve = tokio::spawn(async move {
            let mut lsb = FakeSearchServer::new();
            let mut req = read_request(&mut server).await;
            let first = lsb.accept(&mut req);
            server.write_all(&lsb.page(3, 0)).await.unwrap();
            // Anything further would be an unwanted MORE; the client should
            // close instead, leaving this read at EOF.
            let mut trailing = Vec::new();
            server.read_to_end(&mut trailing).await.unwrap();
            (first, trailing)
        });

        let catalog = drain_ah_list(&mut client, 35, &[], 7)
            .await
            .expect("catalog");
        drop(client);
        let (first, trailing) = serve.await.unwrap();

        assert_eq!(catalog.listings.len(), 3);
        assert_eq!(first, TCP_AH_REQUEST);
        assert!(trailing.is_empty(), "no MORE after a final page");
    }

    #[tokio::test]
    async fn read_frame_splits_coalesced_frames_on_the_length_prefix() {
        let (mut client, mut server) = tokio::io::duplex(256);
        let mut two_frames = Vec::new();
        for fill in [0xAAu8, 0xBB] {
            let len = search::MIN_FRAME_LEN as u16;
            let mut frame = vec![fill; len as usize];
            frame[..2].copy_from_slice(&len.to_le_bytes());
            two_frames.extend_from_slice(&frame);
        }
        client.write_all(&two_frames).await.unwrap();

        let first = read_frame(&mut server).await.unwrap();
        assert_eq!(first.len(), search::MIN_FRAME_LEN);
        assert_eq!(first[2], 0xAA);
        let second = read_frame(&mut server).await.unwrap();
        assert_eq!(second[2], 0xBB);
    }

    #[tokio::test]
    async fn read_frame_rejects_undersized_length_field() {
        let (mut client, mut server) = tokio::io::duplex(64);
        let bad_len = (search::MIN_FRAME_LEN as u16 - 1).to_le_bytes();
        client.write_all(&bad_len).await.unwrap();
        assert!(read_frame(&mut server).await.is_err());
    }

    #[test]
    fn client_keys_are_nonzero_and_distinct() {
        let a = next_client_key();
        let b = next_client_key();
        assert_ne!(a, 0);
        assert_ne!(b, 0);
        assert_ne!(a, b);
    }

    /// The request goes to the configured port, not the compiled default.
    #[tokio::test]
    async fn requests_use_the_configured_search_port() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, SEARCH_PORT);
        let accepted = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut first = [0u8; 4];
            sock.read_exact(&mut first).await.unwrap();
            // Close without answering; the client reports the failure.
        });
        let endpoint = SearchEndpoint {
            host: "127.0.0.1".into(),
            port,
        };
        let result = ah_list(&endpoint, 1, &[]).await;
        accepted
            .await
            .expect("the fixture on the configured port received the request");
        assert!(
            result.is_err(),
            "a closed fixture yields an error, not a catalog"
        );
    }

    fn hex_line(text: &str, label: &str) -> Vec<u8> {
        let hex = text
            .lines()
            .find_map(|line| line.strip_prefix(label))
            .expect("fixture line")
            .trim();
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Replays the reference's Member List exchange: with the reference's
    /// connection words the client must send the captured request bytes, and
    /// the captured answer must decode to the two party members.
    #[tokio::test]
    async fn party_list_replays_the_reference_capture() {
        const CAPTURE: &str =
            include_str!("../../ffxi-proto/testdata/search/group_list_anonymous.hex");
        let request = hex_line(CAPTURE, "request ");
        let response = hex_line(CAPTURE, "response ");
        let client_key = u32::from_le_bytes(request[request.len() - 4..].try_into().unwrap());
        let (mut client, mut server) = tokio::io::duplex(4096);

        let serve = tokio::spawn(async move {
            let sent = read_request(&mut server).await;
            server.write_all(&response).await.unwrap();
            sent
        });
        let players = query_party_list(&mut client, 15, client_key, 0x093D_CEE2)
            .await
            .expect("party list");
        assert_eq!(serve.await.unwrap(), request);

        let rows: Vec<_> = players
            .iter()
            .map(|p| (p.name.as_str(), p.id, p.zone, p.flags1))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("Surveyfoun", Some(16), Some(230), 0x6000),
                ("Surveyfour", Some(15), Some(230), 0x6008),
            ]
        );
    }

    /// Replays the reference's /search exchange in South Gustaberg: the
    /// client sends the captured request bytes and reads both players.
    #[tokio::test]
    async fn player_search_replays_the_reference_capture() {
        const CAPTURE: &str =
            include_str!("../../ffxi-proto/testdata/search/player_search_area.hex");
        let request = hex_line(CAPTURE, "request ");
        let response = hex_line(CAPTURE, "response ");
        let client_key = u32::from_le_bytes(request[request.len() - 4..].try_into().unwrap());
        let (mut client, mut server) = tokio::io::duplex(4096);
        let serve = tokio::spawn(async move {
            let sent = read_request(&mut server).await;
            server.write_all(&response).await.unwrap();
            sent
        });
        let page = query_player_search(
            &mut client,
            PlayerSearchRequest::area(107).expect("one-byte zone"),
            client_key,
            0x093D_CEE2,
        )
        .await
        .expect("player search");
        assert_eq!(serve.await.unwrap(), request);
        assert_eq!(page.total, 2);
        let names: Vec<_> = page.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Surveynat", "Surveyref"]);
    }

    /// A long answer spans several frames after one request; the rows of all
    /// of them are kept.
    #[tokio::test]
    async fn a_player_search_reads_every_frame_of_the_answer() {
        const CAPTURE: &str =
            include_str!("../../ffxi-proto/testdata/search/player_search_area.hex");
        let request = hex_line(CAPTURE, "request ");
        let response = hex_line(CAPTURE, "response ");
        let client_key = u32::from_le_bytes(request[request.len() - 4..].try_into().unwrap());
        let seed = 0x093D_CEE2;
        let query = PlayerSearchRequest::area(107).expect("one-byte zone");
        let mut crypto = SearchCrypto::new();
        crypto.encode_player_search_request_seeded(query.clone(), client_key, seed);
        let plain = crypto.decrypt_response(&response).expect("captured answer");
        let (mut client, mut server) = tokio::io::duplex(4096);
        let serve = tokio::spawn(async move {
            let mut lsb = FakeSearchServer::new();
            lsb.accept(&mut read_request(&mut server).await);
            for last in [false, true] {
                let mut frame = plain.clone();
                if !last {
                    frame[RESPONSE_FLAGS_OFFSET] &= !RESPONSE_FINAL_FLAG;
                }
                server.write_all(&lsb.seal(frame)).await.unwrap();
            }
        });
        let page = query_player_search(&mut client, query, client_key, seed)
            .await
            .expect("player search");
        serve.await.unwrap();
        let names: Vec<_> = page.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Surveynat", "Surveyref", "Surveynat", "Surveyref"]);
    }

    /// Replays the reference's Link List exchange for a one-member shell.
    #[tokio::test]
    async fn linkshell_roster_replays_the_reference_capture() {
        const CAPTURE: &str =
            include_str!("../../ffxi-proto/testdata/search/linkshell_list_singleton.hex");
        let request = hex_line(CAPTURE, "request ");
        let response = hex_line(CAPTURE, "response ");
        let client_key = u32::from_le_bytes(request[request.len() - 4..].try_into().unwrap());
        // The reference's plaintext `len-0x18` word, recovered by decrypting the captured request.
        let seed = 0x093D_CEE2;
        let (mut client, mut server) = tokio::io::duplex(4096);
        let serve = tokio::spawn(async move {
            let sent = read_request(&mut server).await;
            server.write_all(&response).await.unwrap();
            sent
        });
        let players = query_linkshell_roster(&mut client, 7, client_key, seed)
            .await
            .expect("roster");
        assert_eq!(serve.await.unwrap(), request);
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].name, "Surveythrr");
        assert_eq!(players[0].linkshells.unwrap().ids, [7, 0, 0]);
    }
}
