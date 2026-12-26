use super::*;
use crate::entity_table::EntityTable;
use crate::snapshot::{ingest_system, SceneState, EVENT_LOG_CAP};
use crate::source::{SourceEvent, SourceEventUpdate};
use bevy::ecs::system::RunSystemOnce;
use kuluu_snapshot::{SceneDelta, SceneSnapshot, ViewerEvent};

#[derive(Resource, Default)]
struct FixtureSource {
    snapshot: Option<Box<SceneSnapshot>>,
    deltas: Vec<SceneDelta>,
    updates: Vec<SourceEventUpdate>,
}
impl SceneSource for FixtureSource {
    fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
        self.snapshot.take()
    }
    fn drain_deltas(&mut self) -> Vec<SceneDelta> {
        std::mem::take(&mut self.deltas)
    }
    fn drain_events(&mut self) -> Vec<ViewerEvent> {
        panic!("ingestion must consume the paired lane")
    }
    fn drain_event_updates(&mut self) -> Vec<SourceEventUpdate> {
        std::mem::take(&mut self.updates)
    }
}
fn scope(generation: u64) -> ReceiptScope {
    ReceiptScope {
        source_id: 1,
        generation,
        self_id: Some(7),
        zone_id: Some(231),
        zone_generation: generation,
        stage_in_zone: true,
    }
}
fn action(scope: ReceiptScope, catalog: u64, ordinal: u64, effect: u16) -> SourceEventUpdate {
    let mut effects = [None; 32];
    effects[0] = Some(effect);
    SourceEventUpdate::Event(SourceEvent {
        event: ViewerEvent::ActionStarted {
            actor_id: 7,
            action_id: 0xca00,
            action_kind: 8,
            target_id: Some(7),
            result: None,
            animation: None,
            outcome: None,
            first_value: Some(1),
            first_resolution: None,
        },
        action_receipt: Some(Box::new(ActionReceiptFacts {
            scope,
            fold_ordinal: ordinal,
            output_ordinal: ordinal,
            context_epoch: 1,
            catalog_generation: catalog,
            effect_ordinal: Some(ordinal - 1),
            effects: Some(effects),
            self_action_state: Some(0),
        })),
    })
}
fn app(updates: Vec<SourceEventUpdate>) -> App {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<EntityTable>()
        .init_resource::<EventLog>()
        .insert_resource(FixtureSource {
            updates,
            ..Default::default()
        })
        .add_systems(Update, ingest_system::<FixtureSource>);
    app.world_mut()
        .resource_mut::<EventLog>()
        .set_receipt_context(Some((1, 9)));
    app
}
#[test]
fn repeated_identical_actions_are_associated_at_exact_global_indices() {
    let low = SourceEventUpdate::Event(SourceEvent {
        event: ViewerEvent::LowHp { pct: 3 },
        action_receipt: None,
    });
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
        low,
        action(scope(1), 9, 12, 33),
    ]);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::LowHp { pct: 0 });
    let latest = SceneSnapshot {
        received_self_status_effects: Some([Some(255); 32]),
        ..Default::default()
    };
    app.world_mut().resource_mut::<FixtureSource>().snapshot = Some(Box::new(latest));
    app.update();
    let events = app.world().resource::<EventLog>();
    assert_eq!(events.pushed_total, 4);
    assert!(events.action_receipt(0).is_none() && events.action_receipt(2).is_none());
    assert_eq!(
        events.action_receipt(1).unwrap().effects.unwrap()[0],
        Some(48)
    );
    assert_eq!(
        events.action_receipt(3).unwrap().effects.unwrap()[0],
        Some(33)
    );
    assert_eq!(events.action_receipt(1).unwrap().fold_ordinal, 10);
    assert_eq!(events.action_receipt(3).unwrap().fold_ordinal, 12);
    app.world_mut().resource_mut::<FixtureSource>().snapshot =
        Some(Box::new(SceneSnapshot::default()));
    app.world_mut()
        .resource_mut::<FixtureSource>()
        .deltas
        .push(SceneDelta::default());
    app.update();
    let events = app.world().resource::<EventLog>();
    assert_eq!(events.pushed_total, 4);
    assert_eq!(
        events.action_receipt(1).unwrap().effects.unwrap()[0],
        Some(48)
    );
    assert_eq!(
        events.action_receipt(3).unwrap().effects.unwrap()[0],
        Some(33)
    );
}
#[test]
fn scope_and_gap_invalidation_preserve_generic_history_without_reusing_old_facts() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
        SourceEventUpdate::Invalidate,
        action(scope(1), 9, 11, 33),
        SourceEventUpdate::Scope(scope(2)),
        action(scope(2), 9, 12, 22),
    ]);
    app.update();
    let events = app.world().resource::<EventLog>();
    assert_eq!(events.pushed_total, 3);
    assert!(events.action_receipt(0).is_none() && events.action_receipt(1).is_none());
    assert_eq!(events.action_receipt(2).unwrap().scope.generation, 2);
}
#[test]
fn metadata_context_replacement_does_not_requalify_queued_older_facts() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
    ]);
    app.update();
    app.world_mut()
        .resource_mut::<EventLog>()
        .set_receipt_context(Some((1, 10)));
    app.world_mut().resource_mut::<FixtureSource>().updates =
        vec![action(scope(1), 9, 11, 33), action(scope(1), 10, 12, 22)];
    app.update();
    let events = app.world().resource::<EventLog>();
    assert!(events.action_receipt(0).is_none() && events.action_receipt(1).is_none());
    assert_eq!(events.action_receipt(2).unwrap().catalog_generation, 10);
}
#[test]
fn receipt_storage_is_bounded_by_the_existing_event_ring() {
    let mut updates = vec![SourceEventUpdate::Scope(scope(1))];
    updates.extend((0..=EVENT_LOG_CAP).map(|n| action(scope(1), 9, n as u64 + 1, 48)));
    let mut app = app(updates);
    // The log admits at most EVENT_LOG_CAP events a frame; the last one waits for the next.
    app.update();
    app.update();
    let events = app.world().resource::<EventLog>();
    assert_eq!(events.recent.len(), EVENT_LOG_CAP);
    assert_eq!(events.pushed_total, EVENT_LOG_CAP as u64 + 1);
    assert!(events.action_receipt(0).is_none());
    assert_eq!(
        events
            .recent_with_index()
            .filter(|(index, _)| events.action_receipt(*index).is_some())
            .count(),
        EVENT_LOG_CAP
    );
}
#[test]
fn entering_inzone_does_not_replace_same_generation_receipt_history() {
    let mut prior = scope(1);
    prior.stage_in_zone = false;
    let mut app = app(vec![
        SourceEventUpdate::Scope(prior),
        action(prior, 9, 10, 48),
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 11, 33),
    ]);
    app.update();
    let events = app.world().resource::<EventLog>();
    assert!(events.action_receipt(0).is_some() && events.action_receipt(1).is_some());
}
#[derive(Resource, Default)]
struct Legacy {
    events: Vec<ViewerEvent>,
    calls: usize,
}
impl SceneSource for Legacy {
    fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
        None
    }
    fn drain_deltas(&mut self) -> Vec<SceneDelta> {
        vec![]
    }
    fn drain_events(&mut self) -> Vec<ViewerEvent> {
        self.calls += 1;
        std::mem::take(&mut self.events)
    }
}
#[test]
fn legacy_source_and_missing_metadata_preserve_events_without_manufacturing_facts() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<EntityTable>()
        .insert_resource(Legacy {
            events: vec![ViewerEvent::LowHp { pct: 4 }],
            calls: 0,
        })
        .add_plugins(SourceReceiptPlugin::<Legacy>::default())
        .add_systems(PreUpdate, ingest_system::<Legacy>);
    app.update();
    assert_eq!(app.world().resource::<EventLog>().pushed_total, 1);
    assert!(app
        .world()
        .resource::<EventLog>()
        .action_receipt(0)
        .is_none());
    assert_eq!(app.world().resource::<Legacy>().calls, 1);
}
#[test]
fn source_omission_clears_only_owned_receipt_associations() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
    ]);
    app.update();
    app.world_mut().remove_resource::<FixtureSource>();
    app.world_mut()
        .run_system_once(reconcile::<FixtureSource>)
        .unwrap();
    let events = app.world().resource::<EventLog>();
    assert!(events.action_receipt(0).is_none());
    assert_eq!(events.pushed_total, 1);
}

#[test]
fn logout_clear_preserves_global_cursors_and_removes_all_retained_facts() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
    ]);
    app.update();
    let mut events = app.world_mut().resource_mut::<EventLog>();
    events.clear();
    assert_eq!(events.pushed_total, 1);
    assert!(events.recent.is_empty() && events.action_receipt(0).is_none());
}

#[test]
#[should_panic(expected = "only one source receipt context owner")]
fn distinct_source_plugins_cannot_compete_for_metadata_ownership() {
    let mut app = App::new();
    app.add_plugins((
        SourceReceiptPlugin::<FixtureSource>::default(),
        SourceReceiptPlugin::<Legacy>::default(),
    ));
}

#[test]
fn replacing_source_identity_cannot_reuse_same_character_and_zone_facts() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
    ]);
    app.update();
    let mut replacement = scope(1);
    replacement.source_id = 2;
    app.world_mut()
        .resource_mut::<EventLog>()
        .set_receipt_context(Some((2, 9)));
    app.world_mut().resource_mut::<FixtureSource>().updates = vec![
        SourceEventUpdate::Scope(replacement),
        action(replacement, 9, 11, 33),
    ];
    app.update();
    let events = app.world().resource::<EventLog>();
    assert!(events.action_receipt(0).is_none());
    assert_eq!(events.action_receipt(1).unwrap().scope.source_id, 2);
}

#[derive(Resource, Default)]
struct EventChanges(usize);

#[test]
fn idle_context_reconciliation_does_not_mark_event_history_changed() {
    let mut app = App::new();
    app.init_resource::<EventChanges>()
        .init_resource::<Legacy>()
        .add_plugins(SourceReceiptPlugin::<Legacy>::default())
        .add_systems(
            Update,
            (|mut count: ResMut<EventChanges>| count.0 += 1)
                .after(SourceReceiptContextSet)
                .run_if(resource_changed::<EventLog>),
        );
    app.update();
    assert_eq!(app.world().resource::<EventChanges>().0, 1);
    app.update();
    assert_eq!(app.world().resource::<EventChanges>().0, 1);
}

struct EndsDuringPreparation(bool);
impl SceneSource for EndsDuringPreparation {
    fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
        None
    }
    fn drain_deltas(&mut self) -> Vec<SceneDelta> {
        vec![]
    }
    fn drain_events(&mut self) -> Vec<ViewerEvent> {
        vec![]
    }
    fn receipt_source_id(&self) -> Option<u64> {
        self.0.then_some(1)
    }
    fn prepare_receipt_context(&mut self, _generation: Option<u64>) {
        self.0 = false;
    }
}
#[test]
fn source_loss_observed_during_preparation_cannot_retain_the_previous_context() {
    let mut source = EndsDuringPreparation(true);
    assert_eq!(prepare_source_context(Some(&mut source), Some(9)), None);
}

#[test]
fn ring_eviction_and_source_loss_have_distinct_observable_lifecycle_revisions() {
    let mut app = app(vec![
        SourceEventUpdate::Scope(scope(1)),
        action(scope(1), 9, 10, 48),
    ]);
    app.update();
    let revision = app.world().resource::<EventLog>().receipt_revision();
    app.world_mut().resource_mut::<FixtureSource>().updates = (0..EVENT_LOG_CAP)
        .map(|_| {
            SourceEventUpdate::Event(SourceEvent {
                event: ViewerEvent::LowHp { pct: 1 },
                action_receipt: None,
            })
        })
        .collect();
    app.update();
    assert!(app
        .world()
        .resource::<EventLog>()
        .action_receipt(0)
        .is_none());
    assert_eq!(
        app.world().resource::<EventLog>().receipt_revision(),
        revision
    );
    let total = app.world().resource::<EventLog>().pushed_total;
    app.world_mut().resource_mut::<FixtureSource>().updates = vec![SourceEventUpdate::Invalidate];
    app.update();
    assert_eq!(app.world().resource::<EventLog>().pushed_total, total);
    assert!(app.world().resource::<EventLog>().receipt_revision() > revision);
}
