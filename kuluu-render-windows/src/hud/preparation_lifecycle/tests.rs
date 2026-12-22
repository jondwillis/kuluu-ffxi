use super::*;
use std::sync::Arc;

use ffxi_dat::DatRoot;

use super::super::item_dat_root::ItemDatRoot;
use super::super::preparation_gauge::PreparationGaugePlugin;
use kuluu_render_core::spell_catalog::OriginalSpellCatalogPlugins;

fn canonical_app() -> App {
    let mut app = App::new();
    let root =
        DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH")).unwrap();
    app.insert_resource(ItemDatRoot(Some(Arc::new(root))))
        .init_resource::<EventLog>()
        .add_plugins((
            OriginalSpellCatalogPlugins,
            PreparationGaugePlugin,
            PreparationLifecyclePlugin,
        ));
    app.update();
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(7);
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = Some(PreparationAdmission {
        scope: 7,
        local_actor: 3,
        first_event: 0,
        receipts: HashMap::new(),
    });
    app
}

fn receipt(
    actor: u32,
    target: Option<u32>,
    category: u8,
    argument: [u8; 4],
    value: Option<u32>,
) -> ViewerEvent {
    ViewerEvent::ActionStarted {
        actor_id: actor,
        target_id: target,
        action_kind: category,
        action_id: u32::from_le_bytes(argument),
        first_value: value,
        first_resolution: None,
        animation: Some(987),
        result: None,
        outcome: None,
    }
}

fn send(app: &mut App, event: ViewerEvent) -> u64 {
    let ordinal = app.world().resource::<EventLog>().pushed_total;
    let witness = match &event {
        ViewerEvent::ActionStarted {
            actor_id: 3,
            target_id: Some(3),
            ..
        } => PreparationReceiptAdmission::Admitted {
            target: 3,
            status_effects: [None; 32],
        },
        _ => PreparationReceiptAdmission::Rejected,
    };
    if let Some(admission) = app
        .world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
    {
        admission.receipts.insert(ordinal, witness);
        admission.receipts.retain(|index, _| {
            *index >= ordinal.saturating_sub(kuluu_render_core::snapshot::EVENT_LOG_CAP as u64 - 1)
        });
    }
    app.world_mut().resource_mut::<EventLog>().push(event);
    ordinal
}

fn sample(app: &App) -> super::super::preparation_gauge::PreparationSample {
    app.world().resource::<PreparationGauge>().sample()
}

#[test]
fn optional_publisher_without_providers_is_inactive_and_omission_preserves_state() {
    let mut app = App::new();
    app.add_plugins((PreparationGaugePlugin, PreparationLifecyclePlugin));
    app.update();
    assert_eq!(sample(&app).action, None);
    let mut omitted = App::new();
    omitted.add_plugins(PreparationLifecyclePlugin);
    omitted.update();
    assert!(!omitted.world().contains_resource::<PreparationGauge>());
    assert!(!omitted.world().contains_resource::<OriginalSpellCatalog>());
}

#[test]
fn item_terminals_preserve_starts_and_require_admission_without_spell_metadata() {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .add_plugins((PreparationGaugePlugin, PreparationLifecyclePlugin));
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(7);
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = Some(PreparationAdmission {
        scope: 7,
        local_actor: 3,
        first_event: 0,
        receipts: HashMap::new(),
    });
    let action = app
        .world_mut()
        .resource_mut::<PreparationActionIds>()
        .allocate(7, 1);
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 7,
            event: PreparationEvent::Begin {
                action,
                budget: NonZeroU32::new(80).unwrap(),
            },
        });
    app.update();
    send(&mut app, receipt(3, Some(3), 9, *b"ca\xff\0", Some(4112)));
    app.update();
    assert_eq!(sample(&app).action, Some(action));
    assert_eq!(sample(&app).remaining, 80.0);
    for event in [
        receipt(4, Some(3), 9, *b"sp\0\0", Some(0)),
        receipt(3, None, 9, *b"sp\0\0", None),
        receipt(3, Some(4), 9, *b"sp\0\0", Some(0)),
        receipt(3, Some(3), 8, *b"sp\0\0", Some(0)),
    ] {
        send(&mut app, event);
        app.update();
        assert_eq!(sample(&app).action, Some(action));
    }
    let missing = send(&mut app, receipt(3, Some(3), 9, *b"sp\0\0", Some(0)));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .remove(&missing);
    app.update();
    assert_eq!(sample(&app).action, Some(action));
    let mismatch = send(&mut app, receipt(3, Some(3), 9, *b"sp\0\0", Some(0)));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            mismatch,
            PreparationReceiptAdmission::Admitted {
                target: 4,
                status_effects: [None; 32],
            },
        );
    app.update();
    assert_eq!(sample(&app).action, Some(action));
    let terminal = send(&mut app, receipt(3, Some(3), 9, *b"sp\xff\x77", None));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            terminal,
            PreparationReceiptAdmission::Admitted {
                target: 3,
                status_effects: [Some(48); 32],
            },
        );
    app.update();
    assert!(sample(&app).action.is_none());
    let next = app
        .world_mut()
        .resource_mut::<PreparationActionIds>()
        .allocate(7, 1);
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 7,
            event: PreparationEvent::Begin {
                action: next,
                budget: NonZeroU32::new(320).unwrap(),
            },
        });
    app.update();
    assert_eq!(
        sample(&app).action,
        Some(next),
        "Consumed terminals cannot remove a later action"
    );
}

#[test]
#[ignore = "requires explicit qualified November FFXI_DAT_PATH"]
fn mixed_spell_and_item_receipts_keep_their_original_event_order() {
    let mut app = canonical_app();
    send(&mut app, receipt(3, Some(3), 8, *b"ca\0\0", Some(1)));
    send(&mut app, receipt(3, Some(3), 9, *b"sp\0\0", Some(0)));
    app.update();
    assert!(sample(&app).action.is_none());
    send(&mut app, receipt(3, Some(3), 9, *b"sp\0\0", Some(0)));
    send(&mut app, receipt(3, Some(3), 8, *b"ca\0\0", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
    let spell = sample(&app).action;
    send(&mut app, receipt(3, Some(3), 9, *b"ca\0\0", Some(4120)));
    app.update();
    assert_eq!(sample(&app).action, spell);
    let missing = send(&mut app, receipt(3, Some(3), 9, *b"sp\0\0", Some(0)));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .remove(&missing);
    app.update();
    assert_eq!(sample(&app).action, spell);
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn canonical_receipts_gate_starts_preserve_values_and_end_current_in_order() {
    let mut app = canonical_app();
    send(&mut app, receipt(3, Some(3), 8, *b"ca\xff\0", Some(65537)));
    app.update();
    assert_eq!(sample(&app).total, 160.0);
    assert_eq!(sample(&app).action, Some(1));
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 7,
            event: PreparationEvent::Step {
                ordinal: 1,
                factor: 2,
            },
        });
    app.update();
    assert_eq!(sample(&app).remaining, 158.0);
    app.update();
    assert_eq!(sample(&app).remaining, 158.0);

    for event in [
        receipt(4, Some(3), 8, *b"cawh", Some(1)),
        receipt(3, Some(4), 8, *b"cawh", Some(1)),
        receipt(3, None, 8, *b"cawh", Some(1)),
        receipt(3, Some(3), 8, *b"cawh", None),
        receipt(3, Some(3), 8, *b"cawh", Some(0)),
        receipt(3, Some(3), 8, *b"cawh", Some(65000)),
        receipt(3, Some(3), 4, *b"zzzz", Some(1)),
    ] {
        send(&mut app, event);
    }
    app.update();
    assert_eq!(sample(&app).remaining, 158.0);
    let ordinal = send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    let mut effects = [None; 32];
    effects[0] = Some(48);
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            ordinal,
            PreparationReceiptAdmission::Admitted {
                target: 3,
                status_effects: effects,
            },
        );
    app.update();
    assert_eq!(sample(&app).remaining, 158.0);

    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    send(&mut app, receipt(3, Some(3), 8, *b"zzzz", Some(1)));
    app.update();
    assert_eq!(sample(&app).total, 40.0);
    assert_eq!(sample(&app).action, None);
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn source_loss_scope_changes_and_missing_event_edges_do_not_replay_old_casts() {
    let mut app = canonical_app();
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = None;
    app.update();
    assert_eq!(sample(&app).action, None);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = Some(PreparationAdmission {
        scope: 7,
        local_actor: 3,
        first_event: 0,
        receipts: HashMap::new(),
    });
    app.update();
    assert_eq!(sample(&app).action, None);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
    app.world_mut().resource_mut::<ItemDatRoot>().0 = None;
    app.update();
    assert_eq!(sample(&app).action, None);
    let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap()).unwrap();
    app.world_mut().resource_mut::<ItemDatRoot>().0 = Some(Arc::new(root));
    app.update();
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
    for _ in 0..kuluu_render_core::snapshot::EVENT_LOG_CAP + 1 {
        send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    }
    app.update();
    assert_eq!(sample(&app).action, None);
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(8);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert_eq!(sample(&app).action, None);
    let boundary = app.world().resource::<EventLog>().pushed_total;
    {
        let mut source = app.world_mut().resource_mut::<PreparationAdmissionSource>();
        let admission = source.0.as_mut().unwrap();
        admission.scope = 8;
        admission.first_event = boundary;
    }
    app.update();
    assert_eq!(sample(&app).action, None);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn receipt_set_precedes_clock_and_cleanup_preserves_another_input_owner() {
    let mut app = canonical_app();
    app.add_systems(
        Update,
        (|mut inputs: MessageWriter<PreparationGaugeInput>, mut ordinal: Local<u64>| {
            *ordinal += 1;
            inputs.write(PreparationGaugeInput {
                scope: 7,
                event: PreparationEvent::Step {
                    ordinal: *ordinal,
                    factor: 2,
                },
            });
        })
        .after(PreparationLifecycleSet)
        .before(PreparationGaugeSet::Apply),
    );
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert_eq!(sample(&app).remaining, 158.0);
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 7,
            event: PreparationEvent::Begin {
                action: 100000,
                budget: NonZeroU32::new(40).unwrap(),
            },
        });
    app.update();
    assert_eq!(sample(&app).action, Some(100000));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = None;
    app.update();
    assert_eq!(sample(&app).action, Some(100000));
    let boundary = app.world().resource::<EventLog>().pushed_total;
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0 = Some(PreparationAdmission {
        scope: 7,
        local_actor: 3,
        first_event: boundary,
        receipts: HashMap::new(),
    });
    send(&mut app, receipt(3, Some(3), 8, *b"zzzz", Some(144)));
    app.update();
    assert_eq!(sample(&app).action, None);
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn status_witnesses_are_per_receipt_and_unknown_admission_does_not_replay() {
    let mut app = canonical_app();
    let ordinal = send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    let mut effects = [None; 32];
    effects[0] = Some(48);
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            ordinal,
            PreparationReceiptAdmission::Admitted {
                target: 3,
                status_effects: effects,
            },
        );
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    app.update();
    assert_eq!(sample(&app).total, 40.0);
    assert_eq!(sample(&app).action, Some(2));
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    let blocked = send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            blocked,
            PreparationReceiptAdmission::Admitted {
                target: 3,
                status_effects: effects,
            },
        );
    app.update();
    assert_eq!(sample(&app).total, 160.0);
    assert_eq!(sample(&app).action, Some(3));

    let ordinal = send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .remove(&ordinal);
    app.update();
    assert_eq!(sample(&app).action, None);
    app.world_mut()
        .resource_mut::<PreparationAdmissionSource>()
        .0
        .as_mut()
        .unwrap()
        .receipts
        .insert(
            ordinal,
            PreparationReceiptAdmission::Admitted {
                target: 3,
                status_effects: [None; 32],
            },
        );
    app.update();
    assert_eq!(sample(&app).action, None);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn metadata_generation_changes_end_owned_state_and_discard_the_ambiguous_batch() {
    let mut app = canonical_app();
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(1)));
    app.update();
    assert!(sample(&app).action.is_some());
    let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap()).unwrap();
    app.world_mut().resource_mut::<ItemDatRoot>().0 = Some(Arc::new(root));
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    app.update();
    assert_eq!(sample(&app).action, None);
    send(&mut app, receipt(3, Some(3), 8, *b"cawh", Some(144)));
    app.update();
    assert_eq!(sample(&app).total, 40.0);
    assert!(sample(&app).action.is_some());
}
