//! The empty bar over a party member pick holds, then fades
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).

use std::time::Duration;

use bevy::prelude::*;
use kuluu_render_ui::input_mode::{InputMode, MenuStack};
use kuluu_render_ui::menu_nav::{PartyMemberPick, PartyPickAction};

use super::tests::ordinary_help_fixture;
use super::{MenuHelpBar, MenuHelpCaption};
use crate::hud::chrome::{ChromeLayer, PanelChrome};

fn tick(app: &mut App, seconds: f32) {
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
    tick(&mut app, 3.32);
    assert!((caption(&mut app) - full * 0.5).abs() < 0.05);
    assert!((fill(&app, frame) - 0.5).abs() < 0.05);
    assert_eq!(fill(&app, content), 1.0, "panel content stays");

    end_pick(&mut app);
    tick(&mut app, 0.0);
    assert_eq!(caption(&mut app), full);
    assert_eq!(fill(&app, frame), 1.0);
}
