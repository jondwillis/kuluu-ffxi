//! Tests for the key-drive reply lines and the busy refusal.

use tokio::io::Lines;
use tokio::net::tcp::OwnedReadHalf;

use super::*;

const REPLY_WAIT: Duration = Duration::from_secs(5);

async fn listening(busy_after: Duration) -> (SocketAddr, Arc<Mutex<Vec<KeyMsg>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let queue = Arc::new(Mutex::new(Vec::new()));
    tokio::spawn(accept_loop(listener, queue.clone(), None, busy_after));
    (addr, queue)
}

async fn connect(addr: SocketAddr) -> (Lines<BufReader<OwnedReadHalf>>, OwnedWriteHalf) {
    let (read, write) = TcpStream::connect(addr).await.unwrap().into_split();
    (BufReader::new(read).lines(), write)
}

async fn reply(lines: &mut Lines<BufReader<OwnedReadHalf>>) -> serde_json::Value {
    let line = tokio::time::timeout(REPLY_WAIT, lines.next_line())
        .await
        .expect("a reply in time")
        .unwrap()
        .expect("an open connection");
    serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn every_request_line_gets_one_reply() {
    let (addr, queue) = listening(BUSY_AFTER).await;
    let (mut lines, mut write) = connect(addr).await;
    for (request, error) in [
        (r#"{"key":"Enter"}"#, None),
        (r#"{"key":"numpad+","down":true}"#, None),
        (r#"{"camera":{"pitch":0.2}}"#, None),
        (
            r#"{"key":"ArrowSideways"}"#,
            Some("unknown key name: arrowsideways"),
        ),
        (
            r#"{"key":"numpadx","up":true}"#,
            Some("unknown key name: numpadx"),
        ),
        (
            r#"{"key":"numpadx","modifiers":["ctrl"]}"#,
            Some("unknown key name: numpadx"),
        ),
        (r#"{"query":"no_such_query"}"#, Some("unrecognized request")),
        ("not json", Some("unrecognized request")),
    ] {
        write
            .write_all(format!("{request}\n").as_bytes())
            .await
            .unwrap();
        let got = reply(&mut lines).await;
        assert_eq!(got["ack"], error.is_none(), "{request}");
        assert_eq!(got["error"].as_str(), error, "{request}");
    }
    assert_eq!(
        queue.lock().unwrap().len(),
        3,
        "only accepted lines are queued"
    );
}

#[tokio::test]
async fn a_second_connection_is_refused_as_busy_while_the_first_stays() {
    let (addr, _queue) = listening(Duration::from_millis(100)).await;
    let (mut held, mut held_write) = connect(addr).await;
    held_write
        .write_all(b"{\"key\":\"Enter\"}\n")
        .await
        .unwrap();
    assert_eq!(reply(&mut held).await["ack"], true);

    let (mut late, mut late_write) = connect(addr).await;
    late_write
        .write_all(b"{\"key\":\"Enter\"}\n")
        .await
        .unwrap();
    let refusal = reply(&mut late).await;
    assert_eq!(refusal["ack"], false);
    assert!(refusal["error"].as_str().unwrap().starts_with("busy"));

    held_write
        .write_all(b"{\"key\":\"Escape\"}\n")
        .await
        .unwrap();
    assert_eq!(reply(&mut held).await["ack"], true);
}
