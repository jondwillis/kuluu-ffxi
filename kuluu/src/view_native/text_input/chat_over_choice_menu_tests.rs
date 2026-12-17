//! The chat line over an event choice menu (kuluu-next-f6s0.72.13): the menu
//! and its cursor row stay, and the event is not answered.

use super::*;
use bevy::input::keyboard::KeyCode;
use kuluu_snapshot::DialogState;

const ROW: u32 = 2;

fn app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let mut app = cs_input_lock_tests::gate_app(tx);
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<crate::view_native::AppPhase>()
        .add_plugins(ChatInputPlugin)
        .add_systems(
            Update,
            dialog::dialog_input_system
                .after(text_input_system)
                .before(chat::ChatInputDispatchSet)
                .before(mouse_nav_dispatch_system),
        );
    app.world_mut()
        .resource_mut::<NextState<crate::view_native::AppPhase>>()
        .set(crate::view_native::AppPhase::InGame);
    app.update();
    // A VM event frame holds the cutscene input lock, as the Explorer Moogle does.
    app.world_mut()
        .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
        .active = true;
    app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
        event_id: 862,
        choices: vec!["A".into(), "B".into(), "Nowhere".into()],
        ..Default::default()
    });
    app.insert_resource(InputMode::Dialog(DialogCursor {
        cursor: ROW,
        ..Default::default()
    }));
    (app, rx)
}

fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
    app.world_mut()
        .resource_mut::<Messages<KeyboardInput>>()
        .write(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    app.update();
}

fn text(app: &mut App, s: &str) {
    for c in s.chars() {
        let code = match c {
            'h' => KeyCode::KeyH,
            'e' => KeyCode::KeyE,
            'l' => KeyCode::KeyL,
            _ => KeyCode::KeyO,
        };
        press(app, code, Key::Character(c.to_string().into()));
    }
}

fn open_slash(app: &mut App) {
    press(app, KeyCode::Slash, Key::Character("/".into()));
}

fn assert_menu_stays(app: &App, rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) {
    match app.world().resource::<InputMode>() {
        InputMode::Dialog(cursor) => assert_eq!(cursor.cursor, ROW),
        other => panic!("expected the choice menu, got {other:?}"),
    }
    assert!(rx.try_recv().is_err(), "the event must not be answered");
}

#[test]
fn slash_opens_the_line_and_text_goes_to_it() {
    let (mut app, mut rx) = app();
    open_slash(&mut app);
    text(&mut app, "hello");
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("the chat line did not open");
    };
    assert_eq!(buffer.text, "/hello");
    assert_eq!(buffer.dialog_return.as_ref().map(|c| c.cursor), Some(ROW));
    assert!(rx.try_recv().is_err());
}

#[test]
fn chat_binding_opens_an_empty_line() {
    let (mut app, _rx) = app();
    press(&mut app, KeyCode::Space, Key::Space);
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("the chat line did not open");
    };
    assert!(buffer.text.is_empty());
}

#[test]
fn escape_clears_the_text_then_closes_the_line() {
    let (mut app, mut rx) = app();
    open_slash(&mut app);
    text(&mut app, "hello");
    press(&mut app, KeyCode::Escape, Key::Escape);
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("the first Escape must keep the line");
    };
    assert!(buffer.text.is_empty());
    assert_eq!(buffer.dialog_return.as_ref().map(|c| c.cursor), Some(ROW));
    press(&mut app, KeyCode::Escape, Key::Escape);
    assert_menu_stays(&app, &mut rx);
}

#[test]
fn enter_closes_an_empty_line_and_keeps_the_menu() {
    let (mut app, mut rx) = app();
    press(&mut app, KeyCode::Space, Key::Space);
    press(&mut app, KeyCode::Enter, Key::Enter);
    assert_menu_stays(&app, &mut rx);
}

#[test]
fn enter_after_text_closes_the_line_and_keeps_the_menu() {
    let (mut app, mut rx) = app();
    press(&mut app, KeyCode::Space, Key::Space);
    text(&mut app, "hello");
    press(&mut app, KeyCode::Enter, Key::Enter);
    match app.world().resource::<InputMode>() {
        InputMode::Dialog(cursor) => assert_eq!(cursor.cursor, ROW),
        other => panic!("expected the choice menu, got {other:?}"),
    }
    assert!(!matches!(
        rx.try_recv(),
        Ok(AgentCommand::EndEventChoice { .. })
    ));
}

#[test]
fn page_and_menu_keys_stay_consumed() {
    let (mut app, mut rx) = app();
    press(&mut app, KeyCode::PageUp, Key::PageUp);
    press(&mut app, KeyCode::PageDown, Key::PageDown);
    press(&mut app, KeyCode::Minus, Key::Character("-".into()));
    assert_menu_stays(&app, &mut rx);
}

#[test]
fn plain_speech_frames_do_not_open_the_line() {
    let (mut app, _rx) = app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .dialog
        .as_mut()
        .unwrap()
        .choices
        .clear();
    open_slash(&mut app);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Dialog(_)
    ));
}
