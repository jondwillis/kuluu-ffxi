//! The empty bar over a party member pick, over the full-screen log and after a
//! menu holds, then fades
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json,
//! docs/full-log-empty-bar-fade-paired-implement-2d89-20261229.json).

use std::time::Duration;

use bevy::prelude::*;
use kuluu_render_ui::input_mode::{InputMode, MenuStack, PassiveCursorState};
use kuluu_render_ui::menu_nav::{
    LevelSyncQuestion, LevelSyncState, PartyMemberPick, PartyPickAction,
};

use super::tests::{help_texts, ordinary_help_fixture};
use super::{MenuHelpBar, MenuHelpCaption};
use crate::hud::chrome::{ChromeLayer, PanelChrome};

pub(super) fn tick(app: &mut App, seconds: f32) {
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_secs_f32(seconds));
    app.update();
}

fn shown(app: &mut App) -> bool {
    app.world_mut()
        .query_filtered::<&Node, With<MenuHelpBar>>()
        .single(app.world())
        .is_ok_and(|node| node.display != Display::None)
}

fn picking() -> App {
    let mut app = ordinary_help_fixture();
    let mut stack = MenuStack::root();
    stack.party_pick = Some(PartyMemberPick::open_with_rows(
        PartyPickAction::Rearrange,
        &kuluu_snapshot::SceneSnapshot::default(),
        vec![1, 2, 3],
    ));
    app.insert_resource(InputMode::Menu(stack));
    tick(&mut app, 0.0);
    app
}

fn move_cursor(app: &mut App) {
    let mut mode = app.world_mut().resource_mut::<InputMode>();
    let InputMode::Menu(stack) = &mut *mode else {
        panic!("menu mode");
    };
    stack.party_pick.as_mut().expect("the pick").step(true);
}

fn end_pick(app: &mut App) {
    let mut mode = app.world_mut().resource_mut::<InputMode>();
    let InputMode::Menu(stack) = &mut *mode else {
        panic!("menu mode");
    };
    stack.party_pick = None;
}

#[test]
fn the_pick_bar_holds_then_goes_and_stays_gone() {
    let mut app = picking();
    assert!(shown(&mut app));
    tick(&mut app, 3.0);
    assert!(shown(&mut app));
    tick(&mut app, 0.6);
    assert!(!shown(&mut app));
    move_cursor(&mut app);
    tick(&mut app, 0.1);
    assert!(!shown(&mut app), "a later move does not bring it back");
    end_pick(&mut app);
    tick(&mut app, 0.1);
    assert!(shown(&mut app), "leaving the pick restores the help");
}

#[test]
fn a_cursor_move_during_the_hold_starts_the_fade() {
    let mut app = picking();
    tick(&mut app, 1.0);
    move_cursor(&mut app);
    tick(&mut app, 0.0);
    assert!(shown(&mut app));
    tick(&mut app, 0.4);
    assert!(!shown(&mut app));
}

#[test]
fn the_full_log_bar_fades_on_its_own_clock_and_a_cursor_move_does_not_start_it() {
    let mut app = ordinary_help_fixture();
    let mut log = PassiveCursorState::fresh_chat();
    let set = |app: &mut App, log: PassiveCursorState, seconds: f32| {
        app.insert_resource(InputMode::PassiveCursor(log));
        tick(app, seconds);
        shown(app)
    };
    assert!(set(&mut app, log, 5.0), "the focused log keeps its help");
    log.chat_expanded = true;
    assert!(set(&mut app, log, 0.0), "the hold starts at the full log");
    log.full_log_cursor += 1;
    assert!(set(&mut app, log, 1.0));
    assert!(set(&mut app, log, 2.0), "a cursor move starts no fade");
    assert!(!set(&mut app, log, 0.6));
}

#[test]
fn the_link_menu_over_the_log_stops_the_clock_of_the_empty_bar() {
    let mut app = ordinary_help_fixture();
    let mut log = PassiveCursorState::fresh_chat();
    log.chat_expanded = true;
    let set = |app: &mut App, log: PassiveCursorState, seconds: f32| {
        app.insert_resource(InputMode::PassiveCursor(log));
        tick(app, seconds);
        shown(app)
    };
    set(&mut app, log, 0.0);
    assert!(set(&mut app, log, 1.0));
    log.link_menu = Some(crate::hud::link_menu::ROW_TELL);
    assert!(set(&mut app, log, 4.5), "the Link menu has help");
    log.link_menu = None;
    assert!(set(&mut app, log, 0.0));
    assert!(set(&mut app, log, 2.0), "1.0 s before the menu counts");
    assert!(!set(&mut app, log, 0.4));
}

#[test]
fn a_closed_menu_leaves_the_empty_bar_over_the_world_for_the_hold() {
    let mut app = ordinary_help_fixture();
    app.insert_resource(InputMode::World);
    tick(&mut app, 0.0);
    assert!(!shown(&mut app), "no menu was open");
    for menu in [
        InputMode::Menu(MenuStack::root()),
        InputMode::PassiveCursor(PassiveCursorState::fresh_chat()),
    ] {
        app.insert_resource(menu);
        tick(&mut app, 0.0);
        assert!(shown(&mut app));
        app.insert_resource(InputMode::World);
        tick(&mut app, 0.0);
        tick(&mut app, 3.0);
        assert!(shown(&mut app));
        assert!(help_texts(app.world_mut()).iter().all(String::is_empty));
        tick(&mut app, 0.4);
        assert!(!shown(&mut app));
    }
}

/// A side-by-side question blanks the bar, which then fades as over the log
/// (docs/charts/hud-animation-timing.md#empty-help-bar).
#[test]
fn a_question_with_no_help_fades_the_bar_and_text_brings_it_back() {
    let mut app = ordinary_help_fixture();
    let mut stack = MenuStack::root();
    stack.level_sync = Some(Box::new(LevelSyncState {
        cursor: 0,
        question: Some(LevelSyncQuestion::new("Member".into(), true)),
        submit: false,
        zone_generation: 0,
    }));
    app.insert_resource(InputMode::Menu(stack));
    tick(&mut app, 0.0);
    tick(&mut app, 0.0);
    tick(&mut app, 3.0);
    assert!(shown(&mut app));
    tick(&mut app, 0.4);
    assert!(!shown(&mut app));
    tick(&mut app, 5.0);
    assert!(!shown(&mut app), "it does not return by itself");
    app.insert_resource(InputMode::Menu(MenuStack::root()));
    tick(&mut app, 0.0);
    assert!(shown(&mut app));
}

/// The key handler runs between the clock and the bar update of one frame.
#[test]
fn a_menu_that_closes_within_a_frame_leaves_the_empty_bar_for_the_hold() {
    #[derive(Resource)]
    struct CloseNow;
    let mut app = ordinary_help_fixture();
    app.add_systems(
        Update,
        (|mut commands: Commands, mut mode: ResMut<InputMode>| {
            *mode = InputMode::World;
            commands.remove_resource::<CloseNow>();
        })
        .run_if(resource_exists::<CloseNow>)
        .after(super::empty_fade::advance_empty_fade)
        .before(super::update_menu_help_bar),
    );
    app.insert_resource(InputMode::Menu(MenuStack::root()));
    tick(&mut app, 0.0);
    tick(&mut app, 0.1);
    app.insert_resource(CloseNow);
    tick(&mut app, 0.1);
    assert!(shown(&mut app), "the bar stays in the closing frame");
    tick(&mut app, 0.0);
    tick(&mut app, 3.0);
    assert!(shown(&mut app));
    tick(&mut app, 0.4);
    assert!(!shown(&mut app));
}

#[test]
fn a_closing_event_map_empties_the_bar_through_the_next_event_line() {
    use crate::hud::map_screen::MapScreenState;
    use kuluu_render_ui::input_mode::{DialogCursor, MenuKind};
    let mut app = ordinary_help_fixture();
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Map);
    app.insert_resource(InputMode::Menu(stack));
    app.insert_resource(MapScreenState {
        close_opacity: Some(1.0),
        ..default()
    });
    tick(&mut app, 0.0);
    assert!(shown(&mut app));
    assert!(help_texts(app.world_mut()).iter().all(String::is_empty));
    tick(&mut app, 0.5);
    app.insert_resource(MapScreenState::default());
    app.insert_resource(InputMode::World);
    tick(&mut app, 0.5);
    app.insert_resource(InputMode::Dialog(DialogCursor::default()));
    tick(&mut app, 2.0);
    assert!(
        shown(&mut app),
        "the hold counts from the start of the close"
    );
    tick(&mut app, 0.4);
    assert!(!shown(&mut app));
}

#[test]
fn the_fade_dims_the_captions_and_the_following_panel_and_restores_them() {
    let mut app = picking();
    let follower = app
        .world_mut()
        .spawn((PanelChrome::FOLLOWS_HELP_BAR, Node::default()))
        .id();
    let frame = app
        .world_mut()
        .spawn((
            ChromeLayer,
            BackgroundColor(Color::WHITE),
            ChildOf(follower),
        ))
        .id();
    let content = app
        .world_mut()
        .spawn((BackgroundColor(Color::WHITE), ChildOf(follower)))
        .id();
    let caption = |app: &mut App| {
        app.world_mut()
            .query_filtered::<&TextColor, With<MenuHelpCaption>>()
            .single(app.world())
            .map(|color| color.0.alpha())
            .expect("the Help caption")
    };
    let fill = |app: &App, entity| {
        app.world()
            .get::<BackgroundColor>(entity)
            .unwrap()
            .0
            .alpha()
    };
    let full = caption(&mut app);

    // Halfway through the fade.
    tick(&mut app, 3.0 + 1.0 / 6.0);
    assert!((caption(&mut app) - full * 0.5).abs() < 0.05);
    assert!((fill(&app, frame) - 0.5).abs() < 0.05);
    assert_eq!(fill(&app, content), 1.0, "panel content stays");

    // The bar comes back from its level at the same rate.
    end_pick(&mut app);
    tick(&mut app, 0.0);
    assert!((fill(&app, frame) - 0.5).abs() < 0.05);
    tick(&mut app, 0.1);
    assert!((fill(&app, frame) - 0.8).abs() < 0.05);
    tick(&mut app, 0.1);
    assert_eq!(caption(&mut app), full);
    assert_eq!(fill(&app, frame), 1.0);
}
