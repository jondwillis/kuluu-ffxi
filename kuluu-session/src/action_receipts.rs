//! Immutable native action facts from the authoritative session fold.
//! These facts do not establish original actor validity or preparation admission.

use crate::state::{AgentEvent, SessionState, Stage};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tokio::sync::broadcast;

/// Bounded subscribers must invalidate pending actions on `Lagged` or `Closed`.
/// A later snapshot cannot recover missing action edges.
pub struct ActionReceiptReceiver {
    rx: broadcast::Receiver<ActionReceiptUpdate>,
    context: Arc<AtomicU64>,
    source_id: u64,
}

impl ActionReceiptReceiver {
    pub fn source_id(&self) -> u64 {
        self.source_id
    }

    /// Starts a new consumer context. Already enqueued events retain their previous token.
    pub fn renew_context(&mut self) -> u64 {
        self.context
            .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
                value.checked_add(1)
            })
            .expect("action receipt context exhausted")
            + 1
    }

    pub async fn recv(&mut self) -> Result<ActionReceiptUpdate, broadcast::error::RecvError> {
        self.rx.recv().await
    }
    pub fn try_recv(&mut self) -> Result<ActionReceiptUpdate, broadcast::error::TryRecvError> {
        self.rx.try_recv()
    }
}

/// Bound output ownership for one authoritative folder; construct it with [`subscribe`].
pub struct ActionReceiptSender {
    tx: broadcast::Sender<ActionReceiptUpdate>,
    source_id: u64,
}

impl ActionReceiptSender {
    pub(crate) fn source_id(&self) -> u64 {
        self.source_id
    }
}

/// Binds one lossless folder and its bounded output to a shared consumer-context token.
/// Pass the input and sender together to `run_event_folder_with_action_receipts`.
pub fn subscribe(
    events: &crate::event_bus::EventSender,
    capacity: usize,
) -> (
    crate::event_bus::FoldReceiver,
    ActionReceiptSender,
    ActionReceiptReceiver,
) {
    static NEXT_SOURCE: AtomicU64 = AtomicU64::new(1);
    let source_id = NEXT_SOURCE
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .expect("action receipt source identity exhausted");
    let context = Arc::new(AtomicU64::new(0));
    let input = events.subscribe_fold_with_context(context.clone(), Some(source_id));
    let (tx, rx) = broadcast::channel(capacity);
    (
        input,
        ActionReceiptSender { tx, source_id },
        ActionReceiptReceiver {
            rx,
            context,
            source_id,
        },
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionReceiptScope {
    /// Process-local source identity; restarting a folder creates a different source.
    pub source_id: u64,
    pub generation: u64,
    pub self_id: Option<u32>,
    pub zone_id: Option<u16>,
    pub zone_generation: u64,
    pub stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceivedActionEffects {
    pub fold_ordinal: u64,
    /// Complete received slots, preserving empty entries.
    pub slots: [Option<u16>; 32],
}

#[derive(Clone, Debug)]
pub struct FoldedActionReceipt {
    pub scope: ActionReceiptScope,
    pub fold_ordinal: u64,
    pub output_ordinal: u64,
    /// Consumer context captured at emission, before the event entered the folder queue.
    pub context_epoch: u64,
    /// `None` means unknown. A complete empty receipt remains `Some` with empty slots.
    pub self_effects: Option<ReceivedActionEffects>,
    /// The self action state (0x037 byte `0x30`) at this fold boundary. `None`
    /// means no self receipt since the last scope boundary.
    pub self_action_state: Option<u8>,
    action: AgentEvent,
}

impl FoldedActionReceipt {
    /// The exact `ActionStarted` event processed at this fold boundary.
    pub fn action(&self) -> &AgentEvent {
        &self.action
    }
}

#[derive(Clone, Debug)]
pub enum ActionReceiptUpdate {
    /// Discard pending actions from earlier source generations.
    ScopeChanged {
        scope: ActionReceiptScope,
        fold_ordinal: u64,
        output_ordinal: u64,
    },
    Action(Box<FoldedActionReceipt>),
    /// Other folded events retain their order beside actions for a single-lane bridge.
    Event {
        scope: ActionReceiptScope,
        fold_ordinal: u64,
        output_ordinal: u64,
        event: Box<AgentEvent>,
    },
}

pub(crate) struct ActionReceiptPublisher {
    tx: broadcast::Sender<ActionReceiptUpdate>,
    scope: ActionReceiptScope,
    account_id: Option<u32>,
    fold_ordinal: u64,
    output_ordinal: u64,
    effects: Option<ReceivedActionEffects>,
    action_state: Option<u8>,
}

impl ActionReceiptPublisher {
    pub(crate) fn new(sender: ActionReceiptSender, state: &SessionState) -> Self {
        let ActionReceiptSender { tx, source_id } = sender;
        let mut publisher = Self {
            tx,
            scope: ActionReceiptScope {
                source_id,
                generation: 0,
                self_id: state.char_id,
                zone_id: state.zone_id,
                zone_generation: state.zone_generation,
                stage: state.stage,
            },
            account_id: state.account_id,
            fold_ordinal: 0,
            output_ordinal: 0,
            effects: None,
            action_state: None,
        };
        publisher.publish_scope();
        publisher
    }

    fn next_output(&mut self) -> u64 {
        let ordinal = self.output_ordinal;
        self.output_ordinal = ordinal
            .checked_add(1)
            .expect("action receipt output exhausted");
        ordinal
    }

    fn publish_scope(&mut self) {
        let output_ordinal = self.next_output();
        let _ = self.tx.send(ActionReceiptUpdate::ScopeChanged {
            scope: self.scope,
            fold_ordinal: self.fold_ordinal,
            output_ordinal,
        });
    }

    pub(crate) fn observe(&mut self, event: &AgentEvent, state: &SessionState, context_epoch: u64) {
        self.fold_ordinal = self
            .fold_ordinal
            .checked_add(1)
            .expect("action receipt fold exhausted");
        let identity_changed = self.scope.self_id != state.char_id
            || self.account_id != state.account_id
            || self.scope.zone_id != state.zone_id
            || self.scope.zone_generation != state.zone_generation;
        let boundary = identity_changed
            || match event {
                AgentEvent::Disconnected { .. }
                | AgentEvent::Reconnected { .. }
                | AgentEvent::ZoneChanged { .. } => true,
                AgentEvent::EntityRemoved { id } => self.scope.self_id == Some(*id),
                AgentEvent::StageChanged { stage } => {
                    !matches!(stage, Stage::InZone)
                        && (self.scope.stage != *stage
                            || matches!(
                                stage,
                                Stage::Idle
                                    | Stage::Authenticating
                                    | Stage::LobbyHandshake
                                    | Stage::Disconnected
                            ))
                }
                _ => false,
            };
        self.scope.self_id = state.char_id;
        self.account_id = state.account_id;
        self.scope.zone_id = state.zone_id;
        self.scope.zone_generation = state.zone_generation;
        self.scope.stage = state.stage;
        if boundary {
            self.scope.generation = self
                .scope
                .generation
                .checked_add(1)
                .expect("action receipt scope exhausted");
            self.effects = None;
            self.action_state = None;
            self.publish_scope();
        }
        if let AgentEvent::SelfStatusEffectsReceived { char_id, effects } = event {
            // Match the reducer's identity and stage gates, including unchanged complete receipts.
            if *char_id != 0
                && state.char_id == Some(*char_id)
                && matches!(
                    state.stage,
                    Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                )
                && state.received_self_status_effects == Some(*effects)
            {
                self.effects = Some(ReceivedActionEffects {
                    fold_ordinal: self.fold_ordinal,
                    slots: *effects,
                });
            }
        }
        if let AgentEvent::SelfServerStatus { status, .. } = event {
            // The reducer stores the byte only for a bound self in a map stage.
            if state.char_id.is_some_and(|id| id != 0)
                && matches!(
                    state.stage,
                    Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                )
                && state.received_self_server_status == Some(*status)
            {
                self.action_state = Some(*status);
            }
        }
        if matches!(event, AgentEvent::ActionStarted { .. }) {
            let output_ordinal = self.next_output();
            let _ = self
                .tx
                .send(ActionReceiptUpdate::Action(Box::new(FoldedActionReceipt {
                    scope: self.scope,
                    fold_ordinal: self.fold_ordinal,
                    output_ordinal,
                    context_epoch,
                    self_effects: self.effects,
                    self_action_state: self.action_state,
                    action: event.clone(),
                })));
        } else {
            let output_ordinal = self.next_output();
            let _ = self.tx.send(ActionReceiptUpdate::Event {
                scope: self.scope,
                fold_ordinal: self.fold_ordinal,
                output_ordinal,
                event: Box::new(event.clone()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event_bus::EventSender;
    use tokio::sync::{mpsc, watch};

    fn connected(account_id: u32, char_id: u32) -> AgentEvent {
        AgentEvent::Connected {
            account_id,
            char_id,
            character: "Fixture".into(),
            zone_id: 231,
        }
    }
    fn effects(char_id: u32, first: Option<u16>) -> AgentEvent {
        let mut slots = [None; 32];
        slots[0] = first;
        AgentEvent::SelfStatusEffectsReceived {
            char_id,
            effects: slots,
        }
    }
    fn action(id: u32) -> AgentEvent {
        AgentEvent::ActionStarted {
            actor_id: 7,
            action_id: id,
            action_kind: 8,
            target_id: Some(7),
            result: None,
            animation: None,
            outcome: None,
            first_value: Some(1),
            first_resolution: None,
        }
    }
    fn ready() -> Vec<AgentEvent> {
        vec![
            connected(100, 7),
            AgentEvent::StageChanged {
                stage: Stage::InZone,
            },
        ]
    }
    async fn fold(
        events: Vec<AgentEvent>,
        capacity: usize,
    ) -> (SessionState, ActionReceiptReceiver) {
        let sender = EventSender::new(1);
        let (input, receipt_tx, receipt_rx) = subscribe(&sender, capacity);
        let (state_tx, state_rx) = watch::channel(SessionState::default());
        let (changes_tx, _changes_rx) = mpsc::unbounded_channel();
        for event in events {
            let _ = sender.send(event);
        }
        drop(sender);
        crate::session::run_event_folder_with_action_receipts(
            input,
            state_tx,
            changes_tx,
            Some(receipt_tx),
        )
        .await;
        let state = state_rx.borrow().clone();
        (state, receipt_rx)
    }
    fn drain(mut receiver: ActionReceiptReceiver) -> Vec<ActionReceiptUpdate> {
        let mut updates = Vec::new();
        loop {
            match receiver.try_recv() {
                Ok(update) => updates.push(update),
                Err(broadcast::error::TryRecvError::Closed) => return updates,
                other => panic!("unexpected receipt result: {other:?}"),
            }
        }
    }
    fn actions(updates: &[ActionReceiptUpdate]) -> Vec<&FoldedActionReceipt> {
        updates
            .iter()
            .filter_map(|update| match update {
                ActionReceiptUpdate::Action(receipt) => Some(receipt.as_ref()),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn delayed_actions_retain_earlier_effects_and_exact_fold_ordinals() {
        let mut events = ready();
        events.extend([
            effects(7, Some(48)),
            action(10),
            effects(7, Some(33)),
            action(11),
            effects(7, None),
        ]);
        let (state, receiver) = fold(events, 32).await;
        assert_eq!(state.received_self_status_effects, Some([None; 32]));
        let updates = drain(receiver);
        let receipts = actions(&updates);
        assert_eq!(receipts.len(), 2);
        assert_eq!((receipts[0].fold_ordinal, receipts[1].fold_ordinal), (4, 6));
        for (receipt, id, effect, ordinal) in [(receipts[0], 10, 48, 3), (receipts[1], 11, 33, 5)] {
            assert!(
                matches!(receipt.action(), AgentEvent::ActionStarted { action_id, first_value: Some(1), .. } if *action_id == id)
            );
            let facts = receipt.self_effects.unwrap();
            assert_eq!(facts.slots[0], Some(effect));
            assert_eq!(facts.fold_ordinal, ordinal);
        }
    }

    #[tokio::test]
    async fn nonmutating_actions_publish_once_and_distinguish_unknown_from_empty() {
        let mut events = ready();
        events.extend([
            action(1),
            effects(99, Some(48)),
            action(2),
            effects(7, None),
            action(3),
            action(4),
        ]);
        let (mut state, receiver) = fold(events, 32).await;
        assert!(!state.apply_event(&action(5)));
        let updates = drain(receiver);
        let receipts = actions(&updates);
        assert_eq!(receipts.len(), 4);
        assert!(receipts[0].self_effects.is_none());
        assert!(receipts[1].self_effects.is_none());
        for receipt in &receipts[2..] {
            assert_eq!(receipt.self_effects.unwrap().slots, [None; 32]);
        }
    }

    #[tokio::test]
    async fn receipts_publish_while_the_live_watch_version_remains_unchanged() {
        let mut initial = SessionState::default();
        for event in ready() {
            initial.apply_event(&event);
        }
        initial.apply_event(&effects(7, Some(48)));
        let sender = EventSender::new(1);
        let (input, receipt_tx, mut receipt_rx) = subscribe(&sender, 32);
        let (state_tx, state_rx) = watch::channel(initial);
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        let folder = tokio::spawn(crate::session::run_event_folder_with_action_receipts(
            input,
            state_tx,
            changes_tx,
            Some(receipt_tx),
        ));
        for event in [effects(7, Some(48)), action(1), action(2)] {
            let _ = sender.send(event);
        }
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            let mut actions = 0;
            while actions < 2 {
                if let ActionReceiptUpdate::Action(receipt) = receipt_rx.recv().await.unwrap() {
                    assert_eq!(receipt.self_effects.unwrap().slots[0], Some(48));
                    actions += 1;
                }
            }
        })
        .await
        .unwrap();
        assert!(!state_rx.has_changed().unwrap());
        assert!(matches!(
            changes_rx.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(sender);
        folder.await.unwrap();
        assert!(matches!(
            receipt_rx.try_recv(),
            Err(broadcast::error::TryRecvError::Closed)
        ));
    }

    #[tokio::test]
    async fn boundaries_revoke_facts_before_later_actions() {
        let cases = [
            AgentEvent::Reconnected { downtime_ms: 10 },
            AgentEvent::Disconnected {
                reason: "fixture".into(),
            },
            AgentEvent::ZoneChanged {
                from: Some(231),
                to: 231,
                myroom: None,
                mog_zone_flag: false,
            },
            AgentEvent::EntityRemoved { id: 7 },
            connected(100, 9),
            connected(101, 7),
            AgentEvent::StageChanged {
                stage: Stage::MapBootstrap,
            },
            AgentEvent::StageChanged {
                stage: Stage::Zoning,
            },
        ];
        for boundary in cases {
            let mut events = ready();
            events.extend([effects(7, Some(48)), action(1), boundary.clone(), action(2)]);
            let (_, receiver) = fold(events, 32).await;
            let updates = drain(receiver);
            let receipts = actions(&updates);
            assert_eq!(receipts.len(), 2);
            assert!(receipts[0].self_effects.is_some());
            assert!(receipts[1].self_effects.is_none(), "{boundary:?}");
            assert!(
                receipts[1].scope.generation > receipts[0].scope.generation,
                "{boundary:?}"
            );
            let boundary_index = updates
                .iter()
                .rposition(|update| matches!(update, ActionReceiptUpdate::ScopeChanged { .. }))
                .unwrap();
            assert!(matches!(
                &updates[boundary_index + 1],
                ActionReceiptUpdate::Event { .. }
            ));
        }
    }

    fn status(status: u8) -> AgentEvent {
        AgentEvent::SelfServerStatus {
            status,
            mount_id: 0,
        }
    }

    #[tokio::test]
    async fn an_action_keeps_the_action_state_that_held_when_it_folded() {
        let mut events = ready();
        events.extend([action(1), status(47), action(2), status(0), action(3)]);
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        let states: Vec<_> = actions(&updates)
            .iter()
            .map(|receipt| receipt.self_action_state)
            .collect();
        assert_eq!(states, [None, Some(47), Some(0)]);
    }

    #[tokio::test]
    async fn a_zone_change_or_reconnect_forgets_the_action_state() {
        for boundary in [
            AgentEvent::Reconnected { downtime_ms: 10 },
            AgentEvent::ZoneChanged {
                from: Some(231),
                to: 231,
                myroom: None,
                mog_zone_flag: false,
            },
        ] {
            let mut events = ready();
            events.extend([status(33), action(1), boundary.clone(), action(2)]);
            let (_, receiver) = fold(events, 32).await;
            let updates = drain(receiver);
            let receipts = actions(&updates);
            assert_eq!(receipts[0].self_action_state, Some(33));
            assert_eq!(receipts[1].self_action_state, None, "{boundary:?}");
        }
    }

    #[tokio::test]
    async fn snapshot_replay_and_other_entity_removal_preserve_current_facts() {
        let mut events = ready();
        events.extend([
            effects(7, Some(48)),
            action(1),
            connected(0, 7),
            AgentEvent::EntityRemoved { id: 99 },
            action(2),
        ]);
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        let receipts = actions(&updates);
        assert_eq!(receipts[0].scope, receipts[1].scope);
        assert_eq!(receipts[0].self_effects, receipts[1].self_effects);
    }

    #[tokio::test]
    async fn same_zone_reconnect_requires_a_new_received_effect_even_if_state_retains_it() {
        let mut events = ready();
        events.extend([
            effects(7, Some(48)),
            action(1),
            AgentEvent::Reconnected { downtime_ms: 1 },
            action(2),
            effects(7, Some(48)),
            action(3),
        ]);
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        let receipts = actions(&updates);
        assert!(receipts[1].self_effects.is_none());
        assert_eq!(receipts[2].self_effects.unwrap().slots[0], Some(48));
        assert_eq!(receipts[2].self_effects.unwrap().fold_ordinal, 7);
        assert_eq!(receipts[1].scope, receipts[2].scope);
    }

    #[tokio::test]
    async fn all_folded_events_keep_one_output_order() {
        let mut events = ready();
        events.extend([action(1), AgentEvent::SetFps { max: 30 }, action(2)]);
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        for (expected, update) in updates.iter().enumerate() {
            let ordinal = match update {
                ActionReceiptUpdate::ScopeChanged { output_ordinal, .. } => *output_ordinal,
                ActionReceiptUpdate::Action(receipt) => receipt.output_ordinal,
                ActionReceiptUpdate::Event { output_ordinal, .. } => *output_ordinal,
            };
            assert_eq!(ordinal, expected as u64);
        }
        let receipts = actions(&updates);
        assert_eq!(receipts[1].fold_ordinal - receipts[0].fold_ordinal, 2);
    }

    #[tokio::test]
    async fn the_optional_lane_preserves_every_event_for_atomic_bridge_replacement() {
        let mut events = ready();
        events.extend([
            effects(7, Some(48)),
            action(1),
            AgentEvent::SetFps { max: 30 },
            action(2),
        ]);
        let expected = serde_json::to_value(&events).unwrap();
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        let mut received = Vec::new();
        let mut ordinals = Vec::new();
        for update in &updates {
            match update {
                ActionReceiptUpdate::Event {
                    event,
                    fold_ordinal,
                    ..
                } => {
                    received.push(event.as_ref());
                    ordinals.push(*fold_ordinal);
                }
                ActionReceiptUpdate::Action(receipt) => {
                    received.push(receipt.action());
                    ordinals.push(receipt.fold_ordinal);
                }
                ActionReceiptUpdate::ScopeChanged { .. } => {}
            }
        }
        assert_eq!(serde_json::to_value(received).unwrap(), expected);
        assert_eq!(ordinals, (1..=6).collect::<Vec<_>>());
    }

    #[tokio::test]
    async fn independent_folders_have_distinct_sources_even_for_identical_scene_identity() {
        let mut sources = Vec::new();
        for _ in 0..2 {
            let mut events = ready();
            events.push(action(1));
            let (_, receiver) = fold(events, 32).await;
            let updates = drain(receiver);
            sources.push(actions(&updates)[0].scope);
        }
        assert_ne!(sources[0].source_id, sources[1].source_id);
        assert_eq!(sources[0].self_id, sources[1].self_id);
        assert_eq!(sources[0].zone_id, sources[1].zone_id);
    }

    #[tokio::test]
    async fn bootstrap_receipts_survive_repeated_stage_and_inzone_transition() {
        let mut events = vec![
            connected(100, 7),
            AgentEvent::StageChanged {
                stage: Stage::Zoning,
            },
        ];
        events.extend([
            effects(7, Some(48)),
            action(1),
            AgentEvent::StageChanged {
                stage: Stage::Zoning,
            },
            AgentEvent::StageChanged {
                stage: Stage::InZone,
            },
            action(2),
        ]);
        let (_, receiver) = fold(events, 32).await;
        let updates = drain(receiver);
        let receipts = actions(&updates);
        assert_eq!(receipts[0].scope.generation, receipts[1].scope.generation);
        assert_eq!(receipts[0].self_effects, receipts[1].self_effects);
        assert_eq!(receipts[1].scope.stage, Stage::InZone);
    }

    #[tokio::test]
    async fn omitted_or_dropped_receipt_output_preserves_existing_folder_state() {
        let mut events = ready();
        events.extend([effects(7, Some(48)), action(1)]);
        let (expected, _) = fold(events.clone(), 32).await;
        for dropped in [false, true] {
            let sender = EventSender::new(1);
            let (input, output) = if dropped {
                let (input, tx, rx) = subscribe(&sender, 1);
                drop(rx);
                (input, Some(tx))
            } else {
                (sender.subscribe_fold(), None)
            };
            let (state_tx, state_rx) = watch::channel(SessionState::default());
            let (changes_tx, _changes_rx) = mpsc::unbounded_channel();
            for event in &events {
                let _ = sender.send(event.clone());
            }
            drop(sender);
            if dropped {
                crate::session::run_event_folder_with_action_receipts(
                    input, state_tx, changes_tx, output,
                )
                .await;
            } else {
                crate::session::run_event_folder(input, state_tx, changes_tx).await;
            }
            assert_eq!(
                serde_json::to_value(&*state_rx.borrow()).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
        }
    }

    #[tokio::test]
    async fn consumer_context_is_captured_before_enqueue_not_during_later_folding() {
        let sender = EventSender::new(1);
        let (input, tx, mut rx) = subscribe(&sender, 32);
        let first = rx.renew_context();
        for event in ready().into_iter().chain([effects(7, Some(48)), action(1)]) {
            let _ = sender.send(event);
        }
        let second = rx.renew_context();
        let _ = sender.send(action(1));
        drop(sender);
        let (state_tx, _) = watch::channel(SessionState::default());
        let (changes_tx, _) = mpsc::unbounded_channel();
        crate::session::run_event_folder_with_action_receipts(
            input,
            state_tx,
            changes_tx,
            Some(tx),
        )
        .await;
        let updates = drain(rx);
        let receipts = actions(&updates);
        assert_eq!(receipts[0].context_epoch, first);
        assert_eq!(receipts[1].context_epoch, second);
        assert_eq!(receipts[0].self_effects, receipts[1].self_effects);
    }

    #[tokio::test]
    #[should_panic(expected = "action receipt input/output ownership mismatch")]
    async fn mismatched_folder_and_output_ownership_is_rejected() {
        let sender = EventSender::new(1);
        let input = sender.subscribe_fold();
        let (_, output, _) = subscribe(&sender, 32);
        let (state_tx, _) = watch::channel(SessionState::default());
        let (changes_tx, _) = mpsc::unbounded_channel();
        crate::session::run_event_folder_with_action_receipts(
            input,
            state_tx,
            changes_tx,
            Some(output),
        )
        .await;
    }

    #[tokio::test]
    async fn bounded_lag_is_explicit_and_folder_completion_closes_the_source() {
        let mut events = ready();
        events.extend((0..10).map(action));
        let (_, mut receiver) = fold(events, 2).await;
        assert!(matches!(
            receiver.try_recv(),
            Err(broadcast::error::TryRecvError::Lagged(_))
        ));
        for id in [8, 9] {
            let ActionReceiptUpdate::Action(receipt) = receiver.try_recv().unwrap() else {
                panic!("expected action")
            };
            assert!(
                matches!(receipt.action(), AgentEvent::ActionStarted { action_id, .. } if *action_id == id)
            );
        }
        assert!(matches!(
            receiver.try_recv(),
            Err(broadcast::error::TryRecvError::Closed)
        ));
    }
}
