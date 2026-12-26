use kuluu_render::source::{SourceEvent, SourceEventUpdate};
use kuluu_render::source_receipts::{ActionReceiptFacts, ReceiptScope};
use kuluu_session::action_receipts::{
    ActionReceiptReceiver, ActionReceiptScope, ActionReceiptUpdate,
};
use kuluu_session::state::Stage;
use kuluu_session::wire_translate::event_to_viewer_event;
use tokio::sync::broadcast::error::TryRecvError;

pub(super) struct FoldedInput {
    receiver: ActionReceiptReceiver,
    catalog: Option<u64>,
    context_epoch: u64,
    scope: Option<ReceiptScope>,
    invalidate: bool,
    closed: bool,
}

fn scope(value: ActionReceiptScope) -> ReceiptScope {
    ReceiptScope {
        source_id: value.source_id,
        generation: value.generation,
        self_id: value.self_id,
        zone_id: value.zone_id,
        zone_generation: value.zone_generation,
        stage_in_zone: value.stage == Stage::InZone,
    }
}

impl FoldedInput {
    pub(super) fn new(receiver: ActionReceiptReceiver) -> Self {
        Self {
            receiver,
            catalog: None,
            context_epoch: 0,
            scope: None,
            invalidate: false,
            closed: false,
        }
    }
    pub(super) fn source_id(&self) -> Option<u64> {
        (!self.closed).then(|| self.receiver.source_id())
    }
    pub(super) fn prepare_context(&mut self, catalog: Option<u64>) {
        if self.catalog != catalog {
            self.catalog = catalog;
            self.invalidate_context();
        }
    }
    pub(super) fn lose_context(&mut self) {
        if self.catalog.is_some() {
            self.catalog = None;
            self.invalidate_context();
        }
    }
    fn invalidate_context(&mut self) {
        self.context_epoch = self.receiver.renew_context();
        self.scope = None;
        self.invalidate = true;
    }
    fn ensure_scope(&mut self, value: ReceiptScope, out: &mut Vec<SourceEventUpdate>) {
        if self.scope != Some(value) {
            self.scope = Some(value);
            out.push(SourceEventUpdate::Scope(value));
        }
    }
    pub(super) fn drain(&mut self) -> Vec<SourceEventUpdate> {
        let mut out = Vec::new();
        if std::mem::take(&mut self.invalidate) {
            out.push(SourceEventUpdate::Invalidate);
        }
        if self.closed {
            return out;
        }
        loop {
            match self.receiver.try_recv() {
                Ok(ActionReceiptUpdate::ScopeChanged { scope: value, .. }) => {
                    self.ensure_scope(scope(value), &mut out)
                }
                Ok(ActionReceiptUpdate::Event {
                    scope: value,
                    event,
                    ..
                }) => {
                    self.ensure_scope(scope(value), &mut out);
                    if let Some(event) = event_to_viewer_event(*event) {
                        out.push(SourceEventUpdate::Event(SourceEvent {
                            event,
                            action_receipt: None,
                        }));
                    }
                }
                Ok(ActionReceiptUpdate::Action(receipt)) => {
                    let value = scope(receipt.scope);
                    self.ensure_scope(value, &mut out);
                    if let Some(event) = event_to_viewer_event(receipt.action().clone()) {
                        let facts = self
                            .catalog
                            .filter(|_| receipt.context_epoch == self.context_epoch)
                            .map(|catalog_generation| {
                                Box::new(ActionReceiptFacts {
                                    scope: value,
                                    fold_ordinal: receipt.fold_ordinal,
                                    output_ordinal: receipt.output_ordinal,
                                    context_epoch: receipt.context_epoch,
                                    catalog_generation,
                                    effect_ordinal: receipt
                                        .self_effects
                                        .map(|effects| effects.fold_ordinal),
                                    effects: receipt.self_effects.map(|effects| effects.slots),
                                    self_action_state: receipt.self_action_state,
                                })
                            });
                        out.push(SourceEventUpdate::Event(SourceEvent {
                            event,
                            action_receipt: facts,
                        }));
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Lagged(skipped)) => {
                    tracing::warn!(
                        skipped,
                        "native folded event stream lagged; receipt context retired"
                    );
                    // Survivors were already enqueued before this renewal and cannot regain eligibility.
                    self.invalidate_context();
                    self.invalidate = false;
                    out.push(SourceEventUpdate::Invalidate);
                }
                Err(TryRecvError::Closed) => {
                    self.closed = true;
                    self.scope = None;
                    out.push(SourceEventUpdate::Invalidate);
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_session::{
        action_receipts,
        event_bus::EventSender,
        state::{AgentEvent, SessionState},
    };
    use tokio::sync::{mpsc, watch};

    struct Fixture {
        events: EventSender,
        state: watch::Receiver<SessionState>,
        input: FoldedInput,
        folder: tokio::task::JoinHandle<()>,
    }
    fn fixture(capacity: usize) -> Fixture {
        let events = EventSender::new(1);
        let (fold, tx, rx) = action_receipts::subscribe(&events, capacity);
        let (state_tx, state) = watch::channel(SessionState::default());
        let (changes, _) = mpsc::unbounded_channel();
        let folder = tokio::spawn(
            kuluu_session::session::run_event_folder_with_action_receipts(
                fold,
                state_tx,
                changes,
                Some(tx),
            ),
        );
        Fixture {
            events,
            state,
            input: FoldedInput::new(rx),
            folder,
        }
    }
    impl Fixture {
        fn ready(&self) {
            let _ = self.events.send(AgentEvent::Connected {
                account_id: 100,
                char_id: 7,
                character: "Fixture".into(),
                zone_id: 231,
            });
            let _ = self.events.send(AgentEvent::StageChanged {
                stage: Stage::InZone,
            });
        }
        fn effects(&self, id: u16) {
            let mut effects = [None; 32];
            effects[0] = Some(id);
            let _ = self.events.send(AgentEvent::SelfStatusEffectsReceived {
                char_id: 7,
                effects,
            });
        }
        fn action(&self) {
            let _ = self.events.send(AgentEvent::ActionStarted {
                actor_id: 7,
                action_id: 0xca00,
                action_kind: 8,
                target_id: Some(7),
                result: None,
                animation: None,
                outcome: None,
                first_value: Some(1),
                first_resolution: None,
            });
        }
        async fn settle(&mut self, id: u16) {
            self.effects(id);
            tokio::time::timeout(
                std::time::Duration::from_secs(2),
                self.state.wait_for(|state| {
                    state
                        .received_self_status_effects
                        .is_some_and(|effects| effects[0] == Some(id))
                }),
            )
            .await
            .unwrap()
            .unwrap();
        }
        async fn finish(self) {
            drop(self.events);
            self.folder.await.unwrap();
        }
    }
    fn receipts(updates: &[SourceEventUpdate]) -> Vec<&ActionReceiptFacts> {
        updates
            .iter()
            .filter_map(|update| match update {
                SourceEventUpdate::Event(envelope) => envelope.action_receipt.as_deref(),
                _ => None,
            })
            .collect()
    }
    fn action_count(updates: &[SourceEventUpdate]) -> usize {
        updates.iter().filter(|update| matches!(update, SourceEventUpdate::Event(envelope) if matches!(envelope.event, kuluu_snapshot::ViewerEvent::ActionStarted { .. }))).count()
    }

    #[tokio::test]
    async fn legacy_native_constructor_preserves_events_without_receipt_capability() {
        use kuluu_render::SceneSource;
        let (_state_tx, state_rx) = watch::channel(SessionState::default());
        let (_changes_tx, changes_rx) = mpsc::unbounded_channel();
        let (tx, rx) = tokio::sync::broadcast::channel(4);
        let mut source = super::super::NativeSource::new(
            &tokio::runtime::Handle::current(),
            state_rx,
            rx,
            changes_rx,
        );
        source.prepare_receipt_context(Some(9));
        tx.send(AgentEvent::LowHp { pct: 4 }).unwrap();
        assert!(source.receipt_source_id().is_none());
        let updates = source.drain_event_updates();
        assert!(
            matches!(updates.as_slice(), [SourceEventUpdate::Event(event)] if matches!(event.event, kuluu_snapshot::ViewerEvent::LowHp { pct: 4 }) && event.action_receipt.is_none())
        );
        assert!(source.drain_events().is_empty());
    }

    #[tokio::test]
    async fn repeated_actions_keep_distinct_receipt_facts_and_generic_order() {
        let mut fixture = fixture(32);
        fixture.input.prepare_context(Some(9));
        fixture.ready();
        fixture.effects(48);
        fixture.action();
        let _ = fixture.events.send(AgentEvent::LowHp { pct: 1 });
        fixture.effects(33);
        fixture.action();
        fixture.settle(255).await;
        let updates = fixture.input.drain();
        assert_eq!(action_count(&updates), 2);
        let events: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                SourceEventUpdate::Event(event) => Some(&event.event),
                _ => None,
            })
            .collect();
        assert!(matches!(
            events.as_slice(),
            [
                kuluu_snapshot::ViewerEvent::ActionStarted { .. },
                kuluu_snapshot::ViewerEvent::LowHp { pct: 1 },
                kuluu_snapshot::ViewerEvent::ActionStarted { .. }
            ]
        ));
        let facts = receipts(&updates);
        assert_eq!(facts.len(), 2);
        assert_eq!(facts[0].effects.unwrap()[0], Some(48));
        assert_eq!(facts[1].effects.unwrap()[0], Some(33));
        assert_ne!(facts[0].fold_ordinal, facts[1].fold_ordinal);
        assert_eq!(facts[0].catalog_generation, 9);
        assert!(fixture.input.drain().is_empty());
        fixture.finish().await;
    }

    #[tokio::test]
    async fn metadata_reload_does_not_qualify_already_queued_actions() {
        let mut fixture = fixture(32);
        fixture.input.prepare_context(Some(1));
        fixture.ready();
        fixture.effects(48);
        fixture.action();
        fixture.input.prepare_context(Some(2));
        fixture.action();
        fixture.settle(255).await;
        let updates = fixture.input.drain();
        assert_eq!(action_count(&updates), 2);
        let actions: Vec<_> = updates
            .iter()
            .filter_map(|update| match update {
                SourceEventUpdate::Event(event)
                    if matches!(
                        event.event,
                        kuluu_snapshot::ViewerEvent::ActionStarted { .. }
                    ) =>
                {
                    Some(event)
                }
                _ => None,
            })
            .collect();
        assert!(actions[0].action_receipt.is_none());
        assert_eq!(
            actions[1]
                .action_receipt
                .as_ref()
                .unwrap()
                .catalog_generation,
            2
        );
        fixture.finish().await;
    }

    #[tokio::test]
    async fn gap_survivors_remain_generic_and_only_fresh_actions_regain_facts() {
        let mut fixture = fixture(4);
        fixture.input.prepare_context(Some(1));
        fixture.ready();
        for _ in 0..10 {
            fixture.action();
        }
        fixture.settle(254).await;
        let survivors = fixture.input.drain();
        assert!(survivors
            .iter()
            .any(|update| matches!(update, SourceEventUpdate::Invalidate)));
        assert!(action_count(&survivors) > 0);
        assert!(receipts(&survivors).is_empty());
        fixture.action();
        fixture.settle(255).await;
        let fresh = fixture.input.drain();
        assert_eq!(action_count(&fresh), 1);
        assert_eq!(receipts(&fresh).len(), 1);
        fixture.finish().await;
    }

    #[tokio::test]
    async fn absent_metadata_and_source_closure_never_leave_qualified_facts() {
        let mut fixture = fixture(32);
        fixture.ready();
        fixture.effects(48);
        fixture.action();
        fixture.settle(255).await;
        assert!(receipts(&fixture.input.drain()).is_empty());
        let Fixture {
            events,
            mut input,
            folder,
            ..
        } = fixture;
        drop(events);
        folder.await.unwrap();
        assert!(input
            .drain()
            .iter()
            .any(|update| matches!(update, SourceEventUpdate::Invalidate)));
        assert!(input.source_id().is_none());
        assert!(input.drain().is_empty());
    }
}

#[cfg(test)]
mod installed_tests {
    use super::*;
    use bevy::prelude::*;
    use kuluu_render::{
        entity_table::EntityTable,
        snapshot::{ingest_system, EventLog, SceneState},
        source_receipts::SourceReceiptPlugin,
        spell_catalog::{OriginalSpellCatalog, OriginalSpellCatalogPlugin},
    };
    use kuluu_session::{
        action_receipts,
        event_bus::EventSender,
        state::{AgentEvent, SessionState},
    };
    use std::sync::Arc;
    use tokio::sync::{mpsc, watch};

    #[tokio::test]
    #[ignore = "requires explicit FFXI_DAT_PATH; exercises installed metadata without a game client"]
    async fn authoritative_folder_to_exact_renderer_index_survives_catalog_replacement() {
        let root = Arc::new(ffxi_dat::archive::open_test_install().expect("set FFXI_DAT_PATH"));
        let events = EventSender::new(1);
        let (input, output, receiver) = action_receipts::subscribe(&events, 64);
        let (state_tx, mut state_rx) = watch::channel(SessionState::default());
        let (changes_tx, changes_rx) = mpsc::unbounded_channel();
        let folder = tokio::spawn(
            kuluu_session::session::run_event_folder_with_action_receipts(
                input,
                state_tx,
                changes_tx,
                Some(output),
            ),
        );
        let source = super::super::NativeSource::with_action_receipts(
            &tokio::runtime::Handle::current(),
            state_rx.clone(),
            receiver,
            changes_rx,
        );
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .insert_resource(source)
            .insert_resource(kuluu_render::hud::item_dat_root::ItemDatRoot(Some(root)))
            .add_plugins((
                OriginalSpellCatalogPlugin,
                SourceReceiptPlugin::<super::super::NativeSource>::default(),
            ))
            .add_systems(
                PreUpdate,
                ingest_system::<super::super::NativeSource>
                    .run_if(resource_exists::<super::super::NativeSource>),
            );
        app.update();
        let generation = app.world().resource::<OriginalSpellCatalog>().generation();
        assert!(app
            .world()
            .resource::<OriginalSpellCatalog>()
            .catalog()
            .is_ok());
        let _ = events.send(AgentEvent::Connected {
            account_id: 100,
            char_id: 7,
            character: "Fixture".into(),
            zone_id: 231,
        });
        let _ = events.send(AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        let action = || AgentEvent::ActionStarted {
            actor_id: 7,
            action_id: 0xca00,
            action_kind: 8,
            target_id: Some(7),
            result: None,
            animation: None,
            outcome: None,
            first_value: Some(1),
            first_resolution: None,
        };
        let effect = |id| {
            let mut effects = [None; 32];
            effects[0] = Some(id);
            AgentEvent::SelfStatusEffectsReceived {
                char_id: 7,
                effects,
            }
        };
        for event in [
            effect(48),
            action(),
            AgentEvent::LowHp { pct: 1 },
            effect(33),
            action(),
            effect(255),
        ] {
            let _ = events.send(event);
        }
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            state_rx.wait_for(|state| {
                state
                    .received_self_status_effects
                    .is_some_and(|effects| effects[0] == Some(255))
            }),
        )
        .await
        .unwrap()
        .unwrap();
        app.update();
        let log = app.world().resource::<EventLog>();
        assert_eq!(log.pushed_total, 3);
        assert_eq!(log.action_receipt(0).unwrap().effects.unwrap()[0], Some(48));
        assert!(log.action_receipt(1).is_none());
        assert_eq!(log.action_receipt(2).unwrap().effects.unwrap()[0], Some(33));
        assert_eq!(
            log.action_receipt(2).unwrap().catalog_generation,
            generation
        );
        let _ = events.send(action());
        let _ = events.send(effect(254));
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            state_rx.wait_for(|state| {
                state
                    .received_self_status_effects
                    .is_some_and(|effects| effects[0] == Some(254))
            }),
        )
        .await
        .unwrap()
        .unwrap();
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(Arc::new(ffxi_dat::archive::open_test_install().unwrap()));
        app.update();
        let next = app.world().resource::<OriginalSpellCatalog>().generation();
        assert!(next > generation);
        assert!((0..4).all(|index| app
            .world()
            .resource::<EventLog>()
            .action_receipt(index)
            .is_none()));
        let _ = events.send(action());
        let _ = events.send(effect(253));
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            state_rx.wait_for(|state| {
                state
                    .received_self_status_effects
                    .is_some_and(|effects| effects[0] == Some(253))
            }),
        )
        .await
        .unwrap()
        .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .resource::<EventLog>()
                .action_receipt(4)
                .unwrap()
                .catalog_generation,
            next
        );
        let revision_before_failure = app.world().resource::<EventLog>().receipt_revision();
        app.world()
            .resource::<super::super::NativeSource>()
            .translator
            .abort();
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while !app
                .world()
                .resource::<super::super::NativeSource>()
                .translator
                .is_finished()
            {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        app.update();
        assert!(app
            .world()
            .resource::<EventLog>()
            .action_receipt(4)
            .is_none());
        assert!(app.world().resource::<EventLog>().receipt_revision() > revision_before_failure);
        app.world_mut()
            .remove_resource::<super::super::NativeSource>();
        app.update();
        assert!(app
            .world()
            .resource::<EventLog>()
            .action_receipt(4)
            .is_none());
        assert_eq!(app.world().resource::<EventLog>().pushed_total, 5);
        drop(events);
        folder.await.unwrap();
    }
}
