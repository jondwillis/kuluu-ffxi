use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use kuluu_session::lobby_client::CharSlot;

use super::super::cues;
use super::super::cursor_row::AnswerRow;
use super::super::input::{pad_press, LobbyKey};
use super::super::warning_mark;
use super::super::{
    LobbyContractsPlugin, LobbyPromptOpen, LoginAfterRename, LoginRequested, SubmittedAfterRename,
};
use super::model::{Choice, ConfirmPrompt, LoginConfirm, LoginConfirmState, Outcome};
use super::view::sync_login_confirm_view;
use super::LoginConfirmPlugin;
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{LauncherState, SelectedChar};
use crate::view_native::AppPhase;

fn shadecheck() -> CharSlot {
    CharSlot {
        name: "Shadecheck".into(),
        ..CharSlot::default()
    }
}

#[test]
fn the_login_prompt_names_the_character_and_defaults_to_yes() {
    let prompt = ConfirmPrompt::login("Shadecheck");
    assert_eq!(prompt.text, "Log in with \"Shadecheck\"?");
    assert_eq!(prompt.choices, [Choice::Yes, Choice::No]);
    assert_eq!(prompt.default_choice, Choice::Yes);
    assert_eq!(LoginConfirm::open(shadecheck()).cursor, Choice::Yes);
}

#[test]
fn enter_on_yes_logs_in_and_right_then_enter_cancels() {
    let mut confirm = LoginConfirm::open(shadecheck());
    assert_eq!(
        confirm.clone().apply(LobbyKey::Confirm),
        Some(Outcome::LogIn(shadecheck()))
    );
    assert_eq!(confirm.apply(LobbyKey::Right), None);
    assert_eq!(confirm.cursor, Choice::No);
    assert_eq!(confirm.apply(LobbyKey::Right), None);
    assert_eq!(confirm.cursor, Choice::No);
    assert_eq!(confirm.apply(LobbyKey::Confirm), Some(Outcome::Cancel));
}

#[test]
fn escape_leaves_the_answer_and_the_cursor_alone() {
    let mut confirm = LoginConfirm::open(shadecheck());
    confirm.apply(LobbyKey::Right);
    let before = confirm.clone();
    assert_eq!(confirm.apply(LobbyKey::Cancel), None);
    assert_eq!(confirm, before);
}

#[test]
fn escape_presses_keep_the_prompt_open_without_a_cue() {
    let mut app = confirm_app();
    cues::capture(&mut app);
    app.world_mut().write_message(LoginRequested(shadecheck()));
    app.update();
    for _ in 0..3 {
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(cues::played(&mut app), Vec::<u32>::new());
    }
    assert!(app.world().resource::<LobbyPromptOpen>().0);
    let open = app.world().resource::<LoginConfirmState>();
    assert_eq!(open.0.as_ref().map(|c| c.cursor), Some(Choice::Yes));
    assert!(app.world().resource::<SelectedChar>().0.is_none());
}

#[test]
fn the_login_prompt_stands_in_the_framed_question_box() {
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::style::{space, theme};

    let mut world = World::new();
    world.insert_resource(LoginConfirmState(Some(LoginConfirm::open(shadecheck()))));
    world.run_system_once(sync_login_confirm_view).unwrap();
    world.flush();

    let mark = world
        .query_filtered::<Entity, With<warning_mark::WarningMark>>()
        .single(&world)
        .expect("one warning mark");
    let line = world.get::<ChildOf>(mark).expect("its line").parent();
    let frame = world.get::<ChildOf>(line).expect("its box").parent();
    assert_eq!(
        world.get::<BorderColor>(frame),
        Some(&BorderColor::all(theme::FRAME_EDGE))
    );
    let node = world.get::<Node>(frame).unwrap();
    assert_eq!(node.min_width, space::MARGIN.times(32.0).val());
    assert_eq!(node.min_height, space::MARGIN.times(9.0).val());
}

/// The reference centres the prompt beside the mark, and its Yes and No are
/// about 118 of the box's 512.
#[test]
fn the_login_box_centres_its_prompt_and_sizes_yes_and_no_to_the_box() {
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::style::space;
    use kuluu_render::hud::typography::ProportionalFace;

    let mut world = World::new();
    world.insert_resource(LoginConfirmState(Some(LoginConfirm::open(shadecheck()))));
    world.run_system_once(sync_login_confirm_view).unwrap();
    world.flush();

    let mark = world
        .query_filtered::<Entity, With<warning_mark::WarningMark>>()
        .single(&world)
        .expect("one warning mark");
    let line = world.get::<ChildOf>(mark).expect("its line").parent();
    let beside = world.get::<Children>(line).expect("the prompt line")[1];
    let node = world.get::<Node>(beside).unwrap();
    assert_eq!(node.flex_grow, 1.0);
    assert_eq!(node.justify_content, JustifyContent::Center);

    let widths: Vec<Val> = world
        .query_filtered::<&Node, With<AnswerRow>>()
        .iter(&world)
        .map(|node| node.min_width)
        .collect();
    let answer = space::MARGIN.times(32.0).times(118.0 / 512.0).val();
    assert_eq!(widths, [answer, answer]);

    assert!(
        world
            .query_filtered::<&Text, With<ProportionalFace>>()
            .iter(&world)
            .any(|text| text.0 == "Log in with \"Shadecheck\"?"),
        "the prompt takes the proportional face"
    );
}

/// The reference draws every question box at the same height, so the login box
/// centres in the area above the footer as the register box does.
#[test]
fn the_login_box_centres_above_the_footer_as_the_other_boxes_do() {
    use bevy::ecs::system::RunSystemOnce;

    let mut world = World::new();
    world.insert_resource(LoginConfirmState(Some(LoginConfirm::open(shadecheck()))));
    world.run_system_once(sync_login_confirm_view).unwrap();
    world.flush();

    let root = world
        .query_filtered::<&Node, With<super::view::LoginConfirmRoot>>()
        .single(&world)
        .expect("one box screen");
    assert_eq!(
        root.padding,
        crate::view_native::launcher_ui::lobby::screen_root().padding
    );
    assert_eq!(root.justify_content, JustifyContent::Center);
    assert_eq!(root.align_items, AlignItems::Center);
}

fn confirm_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_state(AppPhase::Launcher)
        .add_sub_state::<LauncherState>()
        .add_message::<KeyboardInput>()
        .add_message::<crate::view_native::gamepad_input::LauncherNav>()
        .init_resource::<SelectedChar>()
        .add_plugins((LobbyContractsPlugin, LoginConfirmPlugin));
    app.world_mut()
        .resource_mut::<NextState<LauncherState>>()
        .set(LauncherState::CharList);
    app.update();
    app
}

fn press(app: &mut App, key_code: KeyCode) {
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

fn state(app: &App) -> LauncherState {
    app.world().resource::<State<LauncherState>>().get().clone()
}

/// The Enter that chose the slot opens the prompt and does not answer it.
/// The next Enter answers Yes and is the only login submission.
#[test]
fn a_request_opens_the_prompt_and_the_next_enter_logs_in() {
    let mut app = confirm_app();
    app.world_mut().write_message(LoginRequested(shadecheck()));
    press(&mut app, KeyCode::Enter);
    app.update();
    assert!(app.world().resource::<LobbyPromptOpen>().0);
    assert!(app.world().resource::<LoginConfirmState>().0.is_some());
    assert_eq!(state(&app), LauncherState::CharList);

    press(&mut app, KeyCode::Enter);
    app.update();
    app.update();
    assert_eq!(state(&app), LauncherState::ConnectInFlight);
    assert_eq!(
        app.world()
            .resource::<SelectedChar>()
            .0
            .as_ref()
            .map(|c| c.name.as_str()),
        Some("Shadecheck")
    );
    assert!(!app.world().resource::<LobbyPromptOpen>().0);
}

#[test]
fn one_pad_press_answers_the_prompt_once() {
    let mut app = confirm_app();
    pad_press::add_focus_nav(&mut app);
    cues::capture(&mut app);
    app.world_mut().write_message(LoginRequested(shadecheck()));
    app.update();
    pad_press::press(&mut app, LauncherNav::Confirm);
    assert_eq!(cues::played(&mut app), [2]);
    app.update();
    assert_eq!(state(&app), LauncherState::ConnectInFlight);
}

/// No closes the prompt and stays on the roster without a login.
#[test]
fn no_closes_the_prompt_without_logging_in() {
    let mut app = confirm_app();
    app.world_mut().write_message(LoginRequested(shadecheck()));
    app.update();
    press(&mut app, KeyCode::ArrowRight);
    app.update();
    press(&mut app, KeyCode::Enter);
    app.update();
    app.update();
    assert_eq!(state(&app), LauncherState::CharList);
    assert!(app.world().resource::<LoginConfirmState>().0.is_none());
    assert!(!app.world().resource::<LobbyPromptOpen>().0);
    assert!(app.world().resource::<SelectedChar>().0.is_none());
}

/// Escape is silent and leaves the prompt open, as in the reference.
#[test]
fn the_prompt_cues_cursor_and_confirm_and_keeps_escape_silent() {
    let mut app = confirm_app();
    cues::capture(&mut app);
    app.world_mut().write_message(LoginRequested(shadecheck()));
    app.update();
    let steps: [(KeyCode, &[u32]); 4] = [
        (KeyCode::ArrowRight, &[1]),
        (KeyCode::ArrowRight, &[]),
        (KeyCode::ArrowLeft, &[1]),
        (KeyCode::Escape, &[]),
    ];
    for (key, expected) in steps {
        press(&mut app, key);
        app.update();
        assert_eq!(cues::played(&mut app), expected, "{key:?}");
    }
    press(&mut app, KeyCode::Enter);
    app.update();
    assert_eq!(cues::played(&mut app), [2]);
}

/// An accepted rename goes straight to the world login: no prompt, and no
/// state between the roster and the connection.
#[test]
fn an_accepted_rename_logs_in_without_a_prompt() {
    let mut app = confirm_app();
    app.world_mut()
        .write_message(LoginAfterRename(shadecheck()));
    app.update();
    assert!(app.world().contains_resource::<SubmittedAfterRename>());
    assert!(app.world().resource::<LoginConfirmState>().0.is_none());
    app.update();
    assert_eq!(state(&app), LauncherState::ConnectInFlight);
    assert_eq!(
        app.world()
            .resource::<SelectedChar>()
            .0
            .as_ref()
            .map(|c| c.name.as_str()),
        Some("Shadecheck")
    );
}
