//! Session event fan-out (kuluu-next-r6z).
//!
//! Observers (UI bridges, relays, agent sockets) subscribe to a bounded
//! broadcast and may lag. State folders must not: a dropped `ZoneChanged` or
//! self-seed leaves the folded [`SessionState`](crate::state::SessionState)
//! labeled valid while describing the previous zone. [`EventSender`] therefore
//! feeds every folder through its own unbounded queue before it broadcasts, so
//! authoritative mutations reach the fold in emission order without loss.

use std::sync::{Arc, Mutex};

use tokio::sync::{broadcast, mpsc};

use crate::state::AgentEvent;

/// Lossless, ordered event stream for one state folder.
pub type FoldReceiver = mpsc::UnboundedReceiver<AgentEvent>;

#[derive(Debug, Clone)]
pub struct EventSender {
    broadcast: broadcast::Sender<AgentEvent>,
    folds: Arc<Mutex<Vec<mpsc::UnboundedSender<AgentEvent>>>>,
}

impl EventSender {
    pub fn new(capacity: usize) -> Self {
        Self::channel(capacity).0
    }

    /// Mirrors [`broadcast::channel`]: the sender plus one observer receiver.
    pub fn channel(capacity: usize) -> (Self, broadcast::Receiver<AgentEvent>) {
        let (tx, rx) = broadcast::channel(capacity);
        (tx.into(), rx)
    }

    /// Delivers `event` to every live fold receiver, then broadcasts it. The
    /// result reports broadcast delivery only, matching
    /// [`broadcast::Sender::send`]; fold delivery has no failure mode except a
    /// dropped receiver, which is pruned.
    #[allow(clippy::result_large_err)] // the broadcast::Sender::send signature
    pub fn send(
        &self,
        event: AgentEvent,
    ) -> Result<usize, broadcast::error::SendError<AgentEvent>> {
        self.folds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|fold| fold.send(event.clone()).is_ok());
        self.broadcast.send(event)
    }

    /// Lossy observer subscription. Receivers can see `RecvError::Lagged`.
    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.broadcast.subscribe()
    }

    /// Lossless subscription for a state folder. It receives every event sent
    /// after this call, in order.
    pub fn subscribe_fold(&self) -> FoldReceiver {
        let (tx, rx) = mpsc::unbounded_channel();
        self.folds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(tx);
        rx
    }

    pub fn receiver_count(&self) -> usize {
        self.broadcast.receiver_count()
    }
}

impl From<broadcast::Sender<AgentEvent>> for EventSender {
    fn from(broadcast: broadcast::Sender<AgentEvent>) -> Self {
        Self {
            broadcast,
            folds: Arc::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_receivers_do_not_lag_when_broadcast_overflows() {
        let tx = EventSender::new(1);
        let mut observer = tx.subscribe();
        let mut fold = tx.subscribe_fold();
        for max in 0..8u32 {
            let _ = tx.send(AgentEvent::SetFps { max });
        }
        for expected in 0..8u32 {
            match fold.try_recv() {
                Ok(AgentEvent::SetFps { max }) => assert_eq!(max, expected),
                other => panic!("fold lost event {expected}: {other:?}"),
            }
        }
        assert!(matches!(
            observer.try_recv(),
            Err(broadcast::error::TryRecvError::Lagged(7))
        ));
    }

    #[test]
    fn dropped_fold_receivers_are_pruned() {
        let tx = EventSender::new(4);
        drop(tx.subscribe_fold());
        let _ = tx.send(AgentEvent::SetFps { max: 30 });
        assert!(tx.folds.lock().unwrap().is_empty());
    }
}
