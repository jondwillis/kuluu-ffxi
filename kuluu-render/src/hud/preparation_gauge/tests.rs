use super::*;

fn begin(action: u64, budget: u32) -> PreparationEvent {
    PreparationEvent::Begin {
        action,
        budget: NonZeroU32::new(budget).unwrap(),
    }
}

fn apply(gauge: &mut PreparationGauge, event: PreparationEvent) {
    gauge.apply(PreparationGaugeInput { scope: 1, event });
}

fn gauge() -> PreparationGauge {
    let mut gauge = PreparationGauge::default();
    gauge.reconcile_scope(Some(1));
    gauge
}

#[test]
fn replays_retained_positive_cure_and_potion_producer_rows() {
    let trace: serde_json::Value =
        serde_json::from_str(include_str!("o7-semantic-traces.json")).unwrap();
    let mut active_rows = 0;
    let mut updated_rows = 0;
    for phase in trace["phases"].as_array().unwrap() {
        let mut gauge = gauge();
        let mut prior_active = false;
        let rows = phase["rows"].as_array().unwrap();
        let initial = &rows[0];
        assert_eq!(initial[2], false);
        gauge.sample.total = initial[3].as_f64().unwrap() as f32;
        gauge.sample.remaining = initial[4].as_f64().unwrap() as f32;
        gauge.sample.fraction = initial[5].as_f64().unwrap() as f32;
        for row in rows.iter().skip(1) {
            let ordinal = row[0].as_u64().unwrap();
            let active = row[2].as_bool().unwrap();
            let total = row[3].as_f64().unwrap() as f32;
            let remaining = row[4].as_f64().unwrap() as f32;
            if active && !prior_active {
                apply(&mut gauge, begin(1, total as u32));
            }
            if !active && prior_active && gauge.sample.remaining > 0.0 {
                apply(&mut gauge, PreparationEvent::End { action: 1 });
            }
            if !(active && !prior_active && remaining == total) {
                apply(
                    &mut gauge,
                    PreparationEvent::Step {
                        ordinal,
                        factor: row[1].as_i64().unwrap() as i32,
                    },
                );
                if active {
                    updated_rows += 1;
                }
            }
            let actual = gauge.sample();
            assert_eq!(
                actual.action.is_some(),
                active,
                "{}: {ordinal}",
                phase["name"]
            );
            assert_eq!(actual.total, total, "{}: {ordinal}", phase["name"]);
            assert_eq!(actual.remaining, remaining, "{}: {ordinal}", phase["name"]);
            let fraction = row[5].as_f64().unwrap() as f32;
            assert!(
                (actual.fraction - fraction).abs() <= 0.000001,
                "{}: {ordinal}: {actual:?}",
                phase["name"]
            );
            assert_eq!(
                actual.percent(),
                row[6].as_u64().unwrap() as u32,
                "{}: {ordinal}",
                phase["name"]
            );
            active_rows += usize::from(active);
            prior_active = active;
        }
    }
    assert_eq!(active_rows, 576);
    assert_eq!(updated_rows, 572);
}

#[test]
fn zero_is_active_until_the_next_distinct_clock_callback() {
    let mut gauge = gauge();
    apply(&mut gauge, begin(1, 3));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 1,
            factor: 10,
        },
    );
    assert_eq!(gauge.sample().remaining, 0.0);
    assert_eq!(gauge.sample().percent(), 100);
    assert_eq!(gauge.sample().action, Some(1));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 1,
            factor: 10,
        },
    );
    assert_eq!(gauge.sample().action, Some(1));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 2,
            factor: 10,
        },
    );
    assert_eq!(gauge.sample().action, None);
    assert_eq!(gauge.sample().percent(), 100);
}

#[test]
fn nonpositive_factors_still_consume_one_unit() {
    let mut gauge = gauge();
    apply(&mut gauge, begin(1, 160));
    for (ordinal, factor) in [0, -1, i32::MIN].into_iter().enumerate() {
        apply(
            &mut gauge,
            PreparationEvent::Step {
                ordinal: ordinal as u64,
                factor,
            },
        );
    }
    assert_eq!(gauge.sample().remaining, 157.0);
}

#[test]
fn initialization_and_removal_preserve_the_last_fraction() {
    let mut gauge = gauge();
    apply(&mut gauge, begin(1, 160));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 10,
            factor: 58,
        },
    );
    assert_eq!(gauge.sample().percent(), 36);
    apply(&mut gauge, PreparationEvent::End { action: 1 });
    let fraction = gauge.sample().fraction;
    apply(&mut gauge, begin(2, 80));
    assert_eq!(gauge.sample().remaining, 80.0);
    assert_eq!(gauge.sample().fraction, fraction);
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 11,
            factor: 2,
        },
    );
    assert_eq!(gauge.sample().percent(), 2);
}

#[test]
fn duplicate_and_stale_inputs_cannot_restart_or_remove_a_newer_action() {
    let mut gauge = gauge();
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 50,
            factor: 2,
        },
    );
    apply(&mut gauge, begin(1, 160));
    for ordinal in [49, 50, 51, 51] {
        apply(&mut gauge, PreparationEvent::Step { ordinal, factor: 2 });
    }
    assert_eq!(gauge.sample().remaining, 158.0);
    apply(&mut gauge, begin(1, 80));
    assert_eq!(gauge.sample().remaining, 158.0);
    apply(&mut gauge, begin(2, 80));
    apply(&mut gauge, PreparationEvent::End { action: 1 });
    apply(&mut gauge, begin(1, 160));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 51,
            factor: 2,
        },
    );
    assert_eq!(gauge.sample().action, Some(2));
    assert_eq!(gauge.sample().remaining, 80.0);
}

#[test]
fn a_boundary_clears_state_and_rejects_the_previous_scope() {
    let mut gauge = gauge();
    apply(&mut gauge, begin(9, 80));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 3,
            factor: 20,
        },
    );
    gauge.reconcile_scope(None);
    apply(&mut gauge, begin(10, 80));
    assert_eq!(gauge.sample(), PreparationSample::default());
    gauge.reconcile_scope(Some(2));
    apply(&mut gauge, begin(10, 80));
    assert_eq!(gauge.sample(), PreparationSample::default());
    gauge.apply(PreparationGaugeInput {
        scope: 2,
        event: begin(1, 160),
    });
    assert_eq!(gauge.sample().action, Some(1));
}

#[derive(Resource, Default)]
struct Unrelated(u32);

#[derive(Resource, Default)]
struct Seen(PreparationSample);

fn publish(mut inputs: MessageWriter<PreparationGaugeInput>) {
    inputs.write(PreparationGaugeInput {
        scope: 1,
        event: begin(1, 160),
    });
    inputs.write(PreparationGaugeInput {
        scope: 1,
        event: PreparationEvent::Step {
            ordinal: 1,
            factor: 2,
        },
    });
}

fn present(gauge: Res<PreparationGauge>, mut seen: ResMut<Seen>) {
    seen.0 = gauge.sample();
}

#[test]
fn plugin_orders_publication_application_and_presentation() {
    let mut app = App::new();
    app.init_resource::<Seen>()
        .insert_resource(PreparationScope(Some(1)))
        .add_systems(Update, present.in_set(PreparationGaugeSet::Present))
        .add_systems(Update, publish.in_set(PreparationGaugeSet::Publish))
        .add_plugins(PreparationGaugePlugin);
    app.update();
    assert_eq!(app.world().resource::<Seen>().0.remaining, 158.0);
    app.update();
    assert_eq!(app.world().resource::<Seen>().0.remaining, 158.0);
    app.world_mut().resource_mut::<PreparationScope>().0 = None;
    app.update();
    assert_eq!(
        app.world().resource::<Seen>().0,
        PreparationSample::default()
    );
}

#[test]
fn plugin_without_providers_remains_inactive_and_preserves_other_state() {
    let mut app = App::new();
    app.insert_resource(Unrelated(7))
        .add_plugins(PreparationGaugePlugin);
    app.world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>()
        .write(PreparationGaugeInput {
            scope: 1,
            event: begin(1, 160),
        });
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<PreparationGauge>().sample(),
        PreparationSample::default()
    );
    assert_eq!(app.world().resource::<Unrelated>().0, 7);
    let mut omitted = App::new();
    omitted.insert_resource(Unrelated(7));
    omitted.update();
    assert!(!omitted.world().contains_resource::<PreparationGauge>());
    assert!(!omitted.world().contains_resource::<PreparationScope>());
    assert_eq!(omitted.world().resource::<Unrelated>().0, 7);
}

#[test]
fn matches_all_twenty_eight_transcribed_positive_potion_percentages() {
    let pixels: serde_json::Value =
        serde_json::from_str(include_str!("o9-visible-percentages.json")).unwrap();
    let mut gauge = gauge();
    apply(&mut gauge, begin(1, 80));
    let mut matched = 0;
    for ordinal in 433..=472 {
        apply(&mut gauge, PreparationEvent::Step { ordinal, factor: 2 });
        if let Some(row) = pixels["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row[0].as_u64() == Some(ordinal))
        {
            matched += 1;
            assert_eq!(gauge.sample().remaining, row[1].as_f64().unwrap() as f32);
            assert_eq!(gauge.sample().percent(), row[2].as_u64().unwrap() as u32);
        }
    }
    assert_eq!(matched, 28);
}

#[test]
fn remaining_units_truncate_while_open_and_clear_on_removal() {
    let mut gauge = gauge();
    assert_eq!(gauge.remaining_units(), None);
    apply(&mut gauge, begin(1, 600));
    assert_eq!(gauge.remaining_units(), Some(600));
    apply(
        &mut gauge,
        PreparationEvent::Step {
            ordinal: 1,
            factor: 163,
        },
    );
    assert_eq!(gauge.remaining_units(), Some(437));
    apply(&mut gauge, PreparationEvent::End { action: 1 });
    assert_eq!(gauge.remaining_units(), None);
}
