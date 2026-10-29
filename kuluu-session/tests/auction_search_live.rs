//! Live AH search-server smoke test against a running LSB stack: browse a
//! category and fetch an item's sale history over TCP SEARCH_PORT. No map
//! session needed — the search server answers standalone. Skips (passes) when
//! no stack is reachable, matching delivery_box_live.rs.

use std::time::Duration;

use kuluu_session::search_client::{self, SearchEndpoint, SEARCH_PORT};

// vendor/server/docs/Auction Categories.txt (item_basic.aH).
const AH_CATEGORY_CRYSTALS: u8 = 35;

// Body armor: hundreds of items in any stock item DB, so the catalog spans
// many search_handler pages and the TCP_AH_REQUEST_MORE pull gets exercised.
const AH_CATEGORY_BODY: u8 = 18;

// vendor/server/sql/item_basic.sql: itemid 4096 = fire_crystal, a stackable
// Crystals-category item present in every LSB item DB.
const FIRE_CRYSTAL: u16 = 4096;

async fn is_reachable(host: &str, port: u16) -> bool {
    tokio::time::timeout(
        Duration::from_secs(2),
        tokio::net::TcpStream::connect((host, port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

// The search server closes any new socket while >5 sessions from one IP are
// live (vendor/server/src/search/search_handler.cpp SearchHandler ctor), and
// a colima/lima port-forward can hold just-closed sockets open until the
// server's 10s read timeout reaps them (SearchHandler::run withTimeout) — so
// transient failures get retries spaced past that reap window.
const LIVE_ATTEMPTS: usize = 3;
const LIVE_RETRY_DELAY: Duration = Duration::from_secs(11);

async fn with_retry<T, F, Fut>(mut call: F) -> anyhow::Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<T>>,
{
    let mut last = None;
    for attempt in 0..LIVE_ATTEMPTS {
        if attempt > 0 {
            tokio::time::sleep(LIVE_RETRY_DELAY).await;
        }
        match call().await {
            Ok(v) => return Ok(v),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("at least one attempt ran"))
}

#[tokio::test]
async fn auction_browse_and_history_against_live_lsb() {
    let server_host = std::env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    // A containerized trial can publish the search port elsewhere (local trial: 58002).
    let port = std::env::var("SEARCH_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(SEARCH_PORT);
    if !is_reachable(&server_host, port).await {
        eprintln!(
            "skipping: no LSB search server reachable at {server_host}:{port}. \
             Start the stack to run this test."
        );
        return;
    }
    let endpoint = SearchEndpoint {
        host: server_host,
        port,
    };

    let catalog = with_retry(|| search_client::ah_list(&endpoint, AH_CATEGORY_CRYSTALS, &[]))
        .await
        .expect("AH category browse against live search server");
    assert_eq!(
        catalog.listings.len(),
        catalog.total as usize,
        "merged pages must cover the advertised item count"
    );
    for listing in &catalog.listings {
        assert_ne!(listing.item_id, 0, "catalog rows carry real item ids");
    }

    // The regression that made every equipment category time out: only the
    // first page ever arrived, because the follow-up pages were never asked
    // for. A single-page category (Crystals, above) cannot catch it.
    let body = with_retry(|| search_client::ah_list(&endpoint, AH_CATEGORY_BODY, &[]))
        .await
        .expect("multi-page AH category browse");
    assert!(
        body.total as usize > ffxi_proto::search::AH_LIST_ITEMS_PER_PACKET,
        "body armor must span more than one page to be a paging test (got {})",
        body.total
    );
    assert_eq!(
        body.listings.len(),
        body.total as usize,
        "every page merged, not just the first"
    );

    let history = with_retry(|| search_client::ah_history(&endpoint, FIRE_CRYSTAL, true))
        .await
        .expect("AH history against live search server");
    assert_eq!(history.item_id, FIRE_CRYSTAL);
    assert_eq!(history.category, AH_CATEGORY_CRYSTALS as u16);
    assert!(
        history.sales.len() <= ffxi_proto::search::AH_HISTORY_MAX_ROWS,
        "server sends at most the last 10 sales"
    );
}
