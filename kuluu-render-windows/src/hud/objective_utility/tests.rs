use bevy::prelude::*;
use kuluu_snapshot::{
    ObjectiveCountdown, ObjectiveProgressView, ObjectiveRowView, ObjectiveScoreboardView,
    ObjectiveView,
};

use super::column::ObjectiveColumn;
use super::countdown::{now_unix_ms, CountdownBox};
use super::progress::ProgressBlock;
use super::ObjectiveCountdownShown;
use super::*;
use crate::hud::gauge::GaugeFill;
use kuluu_render_core::snapshot::SceneState;

fn app(plugins: impl PluginGroup) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SceneState>()
        .add_plugins(plugins);
    app
}

fn show(app: &mut App, view: ObjectiveView) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .objective = view;
    app.update();
    app.update();
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query_filtered::<(), With<C>>().iter(world).count()
}

fn texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect()
}

fn countdown(secs: u64) -> Option<ObjectiveCountdown> {
    Some(ObjectiveCountdown {
        ends_unix_ms: now_unix_ms() + secs * 1000 - 1,
        warn_secs: 60,
    })
}

fn rows() -> ObjectiveProgressView {
    ObjectiveProgressView::Rows(vec![
        ObjectiveRowView {
            name: "Motivation".into(),
            percent: 70,
            bar: true,
        },
        ObjectiveRowView {
            name: "Pep".into(),
            percent: 0,
            bar: false,
        },
    ])
}

#[test]
fn the_box_opens_above_the_rows_and_closes_with_its_flag() {
    let mut app = app(ObjectiveUtilityPlugins);
    show(
        &mut app,
        ObjectiveView {
            progress: rows(),
            ..default()
        },
    );
    assert_eq!(count::<ObjectiveColumn>(&mut app), 1);
    assert_eq!(count::<CountdownBox>(&mut app), 0);
    assert_eq!(count::<GaugeFill>(&mut app), 1, "Pep has no bar");

    show(
        &mut app,
        ObjectiveView {
            countdown: countdown(595),
            progress: rows(),
            ..default()
        },
    );
    let world = app.world_mut();
    let column = world
        .query_filtered::<&Children, With<ObjectiveColumn>>()
        .single(world)
        .unwrap()
        .to_vec();
    assert!(world.get::<CountdownBox>(column[0]).is_some());
    assert!(world.get::<ProgressBlock>(column[1]).is_some());
    assert!(texts(&mut app).iter().any(|text| text == " 9:55"));

    show(&mut app, ObjectiveView::default());
    assert_eq!(count::<ObjectiveColumn>(&mut app), 0);
    assert_eq!(count::<CountdownBox>(&mut app), 0);
    assert_eq!(count::<ProgressBlock>(&mut app), 0);
}

#[test]
fn the_box_publishes_whether_it_is_up() {
    let mut app = app(ObjectiveUtilityPlugins);
    let up = |app: &App| app.world().resource::<ObjectiveCountdownShown>().0;
    show(&mut app, ObjectiveView::default());
    assert!(!up(&app));
    show(
        &mut app,
        ObjectiveView {
            countdown: countdown(100),
            ..default()
        },
    );
    assert!(up(&app));
    show(&mut app, ObjectiveView::default());
    assert!(!up(&app));
}

#[test]
fn the_scoreboard_names_both_sides_and_the_override() {
    let mut app = app(ObjectiveUtilityPlugins);
    app.insert_resource(super::progress::ObjectiveSideNames(Some(
        ffxi_dat::main_dll::ObjectiveSideLabels {
            first: "Marchland".into(),
            second: "Stronghold".into(),
            second_override: "Balamor's Adumbration".into(),
        },
    )));
    let board = |stronghold_override| ObjectiveView {
        progress: ObjectiveProgressView::Scoreboard(ObjectiveScoreboardView {
            marchland_score: 12,
            stronghold_score: 7,
            marchland_fill: 250,
            stronghold_fill: 1000,
            stronghold_override,
        }),
        ..default()
    };
    show(&mut app, board(false));
    let shown = texts(&mut app);
    for line in ["12 - 7", "Marchland", "Stronghold"] {
        assert!(shown.iter().any(|text| text == line), "{line}");
    }
    assert_eq!(count::<GaugeFill>(&mut app), 2);

    show(&mut app, board(true));
    let shown = texts(&mut app);
    assert!(shown.iter().any(|text| text == "Balamor's Adumbration"));
    assert!(!shown.iter().any(|text| text == "Stronghold"));
    assert_eq!(count::<ProgressBlock>(&mut app), 1);
}

#[test]
fn each_member_can_be_omitted_alone() {
    let mut without_box = app(ObjectiveUtilityPlugins
        .build()
        .disable::<ObjectiveCountdownPlugin>());
    show(
        &mut without_box,
        ObjectiveView {
            countdown: countdown(100),
            ..default()
        },
    );
    assert_eq!(
        count::<ObjectiveColumn>(&mut without_box),
        0,
        "no member draws it"
    );
    assert!(without_box
        .world()
        .get_resource::<ObjectiveCountdownShown>()
        .is_none());

    let mut without_rows = app(ObjectiveUtilityPlugins
        .build()
        .disable::<ObjectiveProgressPlugin>());
    show(
        &mut without_rows,
        ObjectiveView {
            countdown: countdown(100),
            progress: rows(),
            ..default()
        },
    );
    assert_eq!(count::<CountdownBox>(&mut without_rows), 1);
    assert_eq!(count::<ProgressBlock>(&mut without_rows), 0);
    assert!(without_rows
        .world()
        .get_resource::<ObjectiveHelpText>()
        .is_some());

    let mut without_help = app(ObjectiveUtilityPlugins
        .build()
        .disable::<ObjectiveHelpPlugin>());
    show(
        &mut without_help,
        ObjectiveView {
            progress: rows(),
            ..default()
        },
    );
    assert_eq!(count::<ProgressBlock>(&mut without_help), 1);
    assert!(without_help
        .world()
        .get_resource::<ObjectiveHelpText>()
        .is_none());
}
