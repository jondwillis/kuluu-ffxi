use super::*;
use crate::hud::preparation_gauge::PreparationGaugePlugin;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        PreparationGaugePlugin,
        LocalItemPreparationPlugin,
    ));
    app
}

fn request(app: &mut App, scope: u64, ordinal: u64, item_no: u16, target_id: u32) {
    app.world_mut()
        .resource_mut::<Messages<LocalItemPreparationInput>>()
        .write(LocalItemPreparationInput {
            scope,
            ordinal,
            item_no,
            target_id,
        });
    app.update();
}

fn sample(app: &App) -> super::super::preparation_gauge::PreparationSample {
    app.world().resource::<PreparationGauge>().sample()
}

#[test]
fn absent_scope_metadata_and_consumer_do_not_retain_or_publish_attempts() {
    let mut app = app();
    request(&mut app, 1, 1, 4112, 7);
    assert!(sample(&app).action.is_none());
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(1);
    request(&mut app, 1, 2, 4112, 7);
    assert!(sample(&app).action.is_none());
    assert_eq!(app.world().resource::<Cursor>().last_request, Some(2));
    app.update();
    assert!(sample(&app).action.is_none());
    let mut no_consumer = App::new();
    no_consumer.add_plugins((MinimalPlugins, LocalItemPreparationPlugin));
    request(&mut no_consumer, 1, 1, 4112, 7);
    assert!(no_consumer
        .world()
        .get_resource::<PreparationGauge>()
        .is_none());
    let mut omitted = App::new();
    omitted.add_plugins((MinimalPlugins, PreparationGaugePlugin));
    omitted.world_mut().resource_mut::<PreparationScope>().0 = Some(1);
    omitted.update();
    assert!(sample(&omitted).action.is_none());
    assert!(omitted
        .world()
        .get_resource::<Messages<LocalItemPreparationInput>>()
        .is_none());
}

#[test]
fn shared_action_ids_preserve_receipt_minima_and_order_across_publishers() {
    let mut ids = PreparationActionIds::default();
    assert_eq!(ids.allocate(1, 11), 11);
    assert_eq!(ids.allocate(1, 1), 12);
    assert_eq!(ids.allocate(1, 3), 13);
    assert_eq!(ids.allocate(1, 20), 20);
    assert_eq!(ids.allocate(2, 1), 1);
}

#[test]
#[ignore = "requires explicit qualified November FFXI_DAT_PATH"]
fn installed_items_drive_budgets_without_duplicate_resets_or_cross_owner_cleanup() {
    let root =
        Arc::new(ffxi_dat::archive::open_test_install().expect("explicit qualified install"));
    let mut app = app();
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(10);
    request(&mut app, 10, 1, 4112, 7);
    app.insert_resource(ItemDatRoot(Some(root.clone())))
        .init_resource::<ItemIconCache>();
    app.update();
    assert!(
        sample(&app).action.is_none(),
        "Unavailable input must not replay when metadata arrives"
    );
    request(&mut app, 10, 2, 4112, 7);
    assert_eq!(sample(&app).remaining, 80.0);
    let potion = sample(&app).action.unwrap();
    app.update();
    assert_eq!(
        sample(&app).remaining,
        80.0,
        "No clock owner means no invented progress"
    );
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 10,
            event: PreparationEvent::Step {
                ordinal: 1,
                factor: 2,
            },
        });
    app.update();
    assert_eq!(sample(&app).remaining, 78.0);
    request(&mut app, 10, 2, 4112, 7);
    assert_eq!(sample(&app).remaining, 78.0);
    assert_eq!(sample(&app).action, Some(potion));
    request(&mut app, 9, 100, 4120, 7);
    request(&mut app, 10, 3, 4120, 0);
    request(&mut app, 10, 4, 0, 7);
    request(&mut app, 10, 5, 4098, 7);
    assert_eq!(sample(&app).action, Some(potion));
    request(&mut app, 10, 6, 4120, 7);
    assert_eq!(sample(&app).remaining, 320.0);
    let local = sample(&app).action.unwrap();
    assert!(local > potion);
    let received = app
        .world_mut()
        .resource_mut::<PreparationActionIds>()
        .allocate(10, 1);
    assert!(received > local);
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 10,
            event: PreparationEvent::Begin {
                action: received,
                budget: NonZeroU32::new(160).unwrap(),
            },
        });
    app.update();
    app.world_mut().remove_resource::<ItemDatRoot>();
    app.update();
    assert_eq!(
        sample(&app).action,
        Some(received),
        "Local source loss must preserve another publisher's action"
    );
    app.insert_resource(ItemDatRoot(Some(root)));
    request(&mut app, 10, 7, 4112, 7);
    assert_eq!(sample(&app).remaining, 80.0);
    app.world_mut().remove_resource::<ItemIconCache>();
    app.update();
    assert!(sample(&app).action.is_none());
    app.world_mut().resource_mut::<PreparationScope>().0 = None;
    app.update();
    assert_eq!(sample(&app).remaining, 0.0);
    app.init_resource::<ItemIconCache>();
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(11);
    request(&mut app, 10, 8, 4120, 7);
    assert!(sample(&app).action.is_none());
    request(&mut app, 11, 1, 4112, 7);
    assert_eq!(sample(&app).remaining, 80.0);
}
