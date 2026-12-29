//! The `{"target":...}` line: select one actor by server id or zone index.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use kuluu_session::debug_control::TargetSelector;
use tokio::sync::oneshot;

use super::{HostControlRequests, KeyMsg};

pub(super) fn parse(line: &serde_json::Value) -> Option<KeyMsg> {
    let selector = serde_json::from_value(line.get("target")?.clone()).ok()?;
    (line.as_object()?.len() == 1).then_some(KeyMsg::SelectTarget(selector, None))
}

/// Hands one selection to the target owner, which answers it.
pub(super) fn enqueue(
    controls: &mut HostControlRequests,
    selector: TargetSelector,
    reply: Option<oneshot::Sender<serde_json::Value>>,
) {
    let Some(reply) = reply else {
        return;
    };
    match controls.selections.as_mut() {
        Some(selections) => selections.push(selector, reply),
        None => {
            let _ = reply.send(refused("target selection unavailable"));
        }
    }
}

/// Queues one selection and waits for its answer. A selection still queued after the wait
/// selects nothing, because the dropped receiver marks it withdrawn.
pub(super) async fn queued_response(
    queue: &Arc<Mutex<Vec<KeyMsg>>>,
    selector: TargetSelector,
    timeout: Duration,
) -> serde_json::Value {
    let (reply, receiver) = oneshot::channel();
    {
        let Ok(mut queue) = queue.try_lock() else {
            return refused("queue unavailable");
        };
        queue.push(KeyMsg::SelectTarget(selector, Some(reply)));
    }
    match tokio::time::timeout(timeout, receiver).await {
        Ok(Ok(response)) => response,
        Ok(Err(_)) => refused("target selection cancelled"),
        Err(_) => refused("no target selection answer; is the client in game?"),
    }
}

fn refused(error: &str) -> serde_json::Value {
    serde_json::json!({ "ack": false, "error": error })
}
