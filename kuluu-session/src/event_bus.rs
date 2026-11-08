//! Session event fan-out (kuluu-next-r6z).
//!
//! Observers (UI bridges, relays, agent sockets) subscribe to a bounded
//! broadcast and may lag. State folders must not: a dropped `ZoneChanged` or
//! self-seed leaves the folded [`SessionState`](crate::state::SessionState)
//! labeled valid while describing the previous zone. [`EventSender`] therefore
//! feeds every folder through its own unbounded queue before it broadcasts, so
//! authoritative mutations reach the fold in emission order without loss.

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

use tokio::sync::{broadcast, mpsc};

use crate::state::AgentEvent;

/// Lossless, ordered event stream for one state folder.
pub struct FoldReceiver {
    rx: mpsc::UnboundedReceiver<FoldEntry>,
    pub(crate) source_id: Option<u64>,
}

pub(crate) struct FoldEntry {
    pub event: AgentEvent,
    pub context_epoch: u64,
}

impl FoldReceiver {
    pub async fn recv(&mut self) -> Option<AgentEvent> {
        self.rx.recv().await.map(|entry| entry.event)
    }

    pub fn try_recv(&mut self) -> Result<AgentEvent, mpsc::error::TryRecvError> {
        self.rx.try_recv().map(|entry| entry.event)
    }

    pub(crate) async fn recv_stamped(&mut self) -> Option<FoldEntry> {
        self.rx.recv().await
    }
}

#[derive(Debug)]
struct FoldSubscriber {
    tx: mpsc::UnboundedSender<FoldEntry>,
    context: Arc<AtomicU64>,
}

#[derive(Debug, Clone)]
pub struct EventSender {
    broadcast: broadcast::Sender<AgentEvent>,
    folds: Arc<Mutex<Vec<FoldSubscriber>>>,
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
    ///
    /// Concurrent sends share one order across folders and observers.
    /// Observer lag can still omit earlier events.
    #[allow(clippy::result_large_err)] // the broadcast::Sender::send signature
    pub fn send(
        &self,
        event: AgentEvent,
    ) -> Result<usize, broadcast::error::SendError<AgentEvent>> {
        // Retain ownership through broadcast so concurrent senders cannot reverse observer order.
        let mut folds = self
            .folds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        folds.retain(|fold| {
            // Capture consumer context before enqueue; later context changes cannot retag queued events.
            let context_epoch = fold.context.load(Ordering::Acquire);
            fold.tx
                .send(FoldEntry {
                    event: event.clone(),
                    context_epoch,
                })
                .is_ok()
        });
        self.broadcast.send(event)
    }

    /// Lossy observer subscription. Receivers can see `RecvError::Lagged`.
    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.broadcast.subscribe()
    }

    /// Lossless subscription for a state folder. It receives every event sent
    /// after this call, in order.
    pub fn subscribe_fold(&self) -> FoldReceiver {
        self.subscribe_fold_with_context(Arc::new(AtomicU64::new(0)), None)
    }

    pub(crate) fn subscribe_fold_with_context(
        &self,
        context: Arc<AtomicU64>,
        source_id: Option<u64>,
    ) -> FoldReceiver {
        let (tx, rx) = mpsc::unbounded_channel();
        self.folds
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(FoldSubscriber { tx, context });
        FoldReceiver { rx, source_id }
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
    fn concurrent_senders_preserve_one_order_across_folders_and_observers() {
        const PRODUCERS: usize = 4;
        const PER_PRODUCER: usize = 1024;
        const TOTAL: usize = PRODUCERS * PER_PRODUCER;
        for round in 0..4 {
            let tx = EventSender::new(TOTAL);
            let mut observers = [tx.subscribe(), tx.subscribe()];
            let mut folders = [tx.subscribe_fold(), tx.subscribe_fold()];
            let start = std::sync::Barrier::new(PRODUCERS);
            std::thread::scope(|scope| {
                for producer in 0..PRODUCERS {
                    let tx = tx.clone();
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        for ordinal in 0..PER_PRODUCER {
                            let tag = (producer * PER_PRODUCER + ordinal) as u32;
                            assert_eq!(tx.send(AgentEvent::SetFps { max: tag }).unwrap(), 2);
                            if ordinal % 64 == 0 {
                                std::thread::yield_now();
                            }
                        }
                    });
                }
            });
            let tag = |event| match event {
                AgentEvent::SetFps { max } => max,
                other => panic!("unexpected event: {other:?}"),
            };
            let expected: Vec<_> = (0..TOTAL)
                .map(|_| tag(folders[0].try_recv().unwrap()))
                .collect();
            let mut unique = expected.clone();
            unique.sort_unstable();
            assert_eq!(unique, (0..TOTAL as u32).collect::<Vec<_>>());
            let second: Vec<_> = (0..TOTAL)
                .map(|_| tag(folders[1].try_recv().unwrap()))
                .collect();
            assert_eq!(expected, second, "folder order in round{round}");
            for observer in &mut observers {
                for (index, expected) in expected.iter().enumerate() {
                    assert_eq!(
                        *expected,
                        tag(observer.try_recv().unwrap()),
                        "observer order in round{round}, index{index}"
                    );
                }
                assert!(matches!(
                    observer.try_recv(),
                    Err(broadcast::error::TryRecvError::Empty)
                ));
            }
        }
    }

    #[test]
    fn absent_observers_do_not_prevent_fold_delivery() {
        let tx = EventSender::new(1);
        let mut folder = tx.subscribe_fold();
        let error = tx.send(AgentEvent::SetFps { max: 30 }).unwrap_err();
        assert!(matches!(error.0, AgentEvent::SetFps { max: 30 }));
        assert!(matches!(
            folder.try_recv(),
            Ok(AgentEvent::SetFps { max: 30 })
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
