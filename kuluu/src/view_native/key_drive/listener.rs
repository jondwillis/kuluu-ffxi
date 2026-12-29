//! The `FFXI_KEY_DRIVE` TCP listener. One connection is served at a time, and every request line
//! gets one reply line: a query its reading, any other request `{"ack":true}`, or `{"ack":false}`
//! with an `error`. A connection that waits behind the served one is refused as busy.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::OwnedWriteHalf;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::Instant;

use super::{knob_query_reply, queued_state_query_response, select_target, KeyMsg, Request};

/// How long a second connection may wait for the served one to close before it is refused. Longer
/// than a state query's wait, so a driver that closes and reconnects is served.
const BUSY_AFTER: Duration = Duration::from_secs(3);

/// A peer that leaves this much reply unread gets no more replies; its requests still run.
const REPLY_WRITE_LIMIT: Duration = Duration::from_secs(1);

const QUERY_WAIT: Duration = Duration::from_secs(2);

/// Bind and serve the `FFXI_STAIR_DRIVE`-style TCP listener. Each valid request line enqueues one
/// [KeyMsg]. A [`super::KNOB_QUERY`] line is answered on that connection instead. A refused line
/// gets its reason and the connection stays open over a typo. `knob_report` is this build's
/// animation-room surface, or None when the room is not compiled in.
pub async fn serve_key_drive(
    addr: SocketAddr,
    queue: Arc<Mutex<Vec<KeyMsg>>>,
    knob_report: Option<serde_json::Value>,
) {
    let Ok(listener) = TcpListener::bind(addr).await else {
        tracing::warn!(%addr, "FFXI_KEY_DRIVE bind failed");
        return;
    };
    tracing::info!(%addr, "FFXI_KEY_DRIVE listening");
    accept_loop(listener, queue, knob_report, BUSY_AFTER).await;
}

async fn accept_loop(
    listener: TcpListener,
    queue: Arc<Mutex<Vec<KeyMsg>>>,
    knob_report: Option<serde_json::Value>,
    busy_after: Duration,
) {
    let mut waiting: VecDeque<(TcpStream, Instant)> = VecDeque::new();
    loop {
        let sock = match waiting.pop_front() {
            Some((sock, _)) => sock,
            None => match listener.accept().await {
                Ok((sock, _)) => sock,
                Err(_) => break,
            },
        };
        let served = serve_connection(sock, &queue, knob_report.as_ref());
        tokio::pin!(served);
        loop {
            let refuse_at = waiting.front().map(|(_, at)| *at);
            tokio::select! {
                () = &mut served => break,
                Ok((next, _)) = listener.accept() => {
                    waiting.push_back((next, Instant::now() + busy_after));
                }
                () = tokio::time::sleep_until(refuse_at.unwrap_or_else(Instant::now)),
                    if refuse_at.is_some() =>
                {
                    if let Some((late, _)) = waiting.pop_front() {
                        tokio::spawn(refuse_busy(late));
                    }
                }
            }
        }
        release_peer(&queue);
    }
}

async fn serve_connection(
    sock: TcpStream,
    queue: &Arc<Mutex<Vec<KeyMsg>>>,
    knob_report: Option<&serde_json::Value>,
) {
    let (read_half, write_half) = sock.into_split();
    let mut replies = Some(write_half);
    let mut lines = BufReader::new(read_half).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match knob_query_reply(&line, knob_report) {
            Some(reply) => reply,
            None => match decode(&line) {
                Ok(KeyMsg::Query(query)) => queued_state_query_response(queue, query, QUERY_WAIT)
                    .await
                    .to_string(),
                Ok(KeyMsg::SelectTarget(selector, _)) => {
                    select_target::queued_response(queue, selector, QUERY_WAIT)
                        .await
                        .to_string()
                }
                Ok(msg) => match queue.lock() {
                    Ok(mut queue) => {
                        queue.push(msg);
                        accepted()
                    }
                    Err(_) => refused("queue unavailable"),
                },
                Err(error) => {
                    tracing::debug!(line = %line, %error, "FFXI_KEY_DRIVE: refused line");
                    refused(&error)
                }
            },
        };
        write_reply(&mut replies, reply).await;
    }
}

fn accepted() -> String {
    serde_json::json!({ "ack": true }).to_string()
}

fn refused(error: &str) -> String {
    serde_json::json!({ "ack": false, "error": error }).to_string()
}

/// The message a line asks for, or why it is refused.
fn decode(line: &str) -> Result<KeyMsg, String> {
    let unknown_key = |name: &str| format!("unknown key name: {name}");
    match KeyMsg::from_json_line(line) {
        Some(KeyMsg::Tap(name) | KeyMsg::Press(name) | KeyMsg::Release(name))
            if KeyMsg::resolve(&name).is_none() =>
        {
            Err(unknown_key(&name))
        }
        Some(msg) => Ok(msg),
        // A chord with an unknown key fails to parse as a whole.
        None => Err(serde_json::from_str::<serde_json::Value>(line.trim())
            .ok()
            .as_ref()
            .and_then(|v| v.get("key")?.as_str())
            .filter(|name| KeyMsg::resolve(name).is_none())
            .map_or_else(|| "unrecognized request".to_owned(), unknown_key)),
    }
}

/// A failed write ends the replies, not the reading: a driver that closes without reading them
/// still gets every line it sent.
async fn write_reply(replies: &mut Option<OwnedWriteHalf>, mut reply: String) {
    let Some(writer) = replies else {
        return;
    };
    reply.push('\n');
    let written = tokio::time::timeout(REPLY_WRITE_LIMIT, writer.write_all(reply.as_bytes())).await;
    if !matches!(written, Ok(Ok(()))) {
        *replies = None;
    }
}

async fn refuse_busy(mut sock: TcpStream) {
    let line = format!("{}\n", refused("busy: another connection holds key-drive"));
    if sock.write_all(line.as_bytes()).await.is_err() || sock.shutdown().await.is_err() {
        return;
    }
    // Unread request bytes would turn the close into a reset that discards the reply.
    let mut discard = [0u8; 1024];
    let drain = async { while matches!(sock.read(&mut discard).await, Ok(n) if n > 0) {} };
    let _ = tokio::time::timeout(BUSY_AFTER, drain).await;
}

/// Releases what the closed connection held, and drops its chord and pad requests still queued.
fn release_peer(queue: &Arc<Mutex<Vec<KeyMsg>>>) {
    if let Ok(mut q) = queue.lock() {
        q.retain(|msg| {
            !matches!(
                msg,
                KeyMsg::Injection(
                    Request::Chord(_)
                        | Request::PadConnect
                        | Request::PadDisconnect
                        | Request::PadButton(_, _)
                        | Request::PadAxis(_, _)
                )
            )
        });
        q.push(KeyMsg::Injection(Request::PeerReset));
    }
}

#[cfg(test)]
mod tests;
