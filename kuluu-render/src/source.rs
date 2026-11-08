use kuluu_snapshot::{SceneDelta, SceneSnapshot, ViewerEvent};

use crate::source_receipts::{ActionReceiptFacts, ReceiptScope};

pub struct SourceEvent {
    pub event: ViewerEvent,
    pub action_receipt: Option<Box<ActionReceiptFacts>>,
}

pub enum SourceEventUpdate {
    Event(SourceEvent),
    Scope(ReceiptScope),
    Invalidate,
}

pub trait SceneSource: Send + Sync + 'static {
    fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>>;

    fn drain_deltas(&mut self) -> Vec<SceneDelta>;

    fn drain_events(&mut self) -> Vec<ViewerEvent>;

    /// Legacy sources supply events without manufacturing receipt facts.
    fn drain_event_updates(&mut self) -> Vec<SourceEventUpdate> {
        self.drain_events()
            .into_iter()
            .map(|event| {
                SourceEventUpdate::Event(SourceEvent {
                    event,
                    action_receipt: None,
                })
            })
            .collect()
    }

    fn receipt_source_id(&self) -> Option<u64> {
        None
    }

    /// Changed metadata must retire queued facts before they can use the new catalog.
    fn prepare_receipt_context(&mut self, _catalog_generation: Option<u64>) {}
}
