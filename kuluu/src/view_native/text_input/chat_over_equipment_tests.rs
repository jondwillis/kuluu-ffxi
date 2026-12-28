//! The chat line with the Equipment window, the Items window or the Status
//! screen open, and the gear commands that an open window refuses
//! (kuluu-next-1yjl.106, kuluu-next-1yjl.107, kuluu-next-1yjl.117,
//! kuluu-next-1yjl.129, kuluu-next-1yjl.130).

use super::macros::MacroRun;
use super::*;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use bevy::input::keyboard::KeyCode;
use kuluu_render::hud::equip_set::{EquipSet, EquipmentSets, SetPiece};
use kuluu_snapshot::EquippedRef;

const BODY: u8 = 5;
const REMOVE_BODY: &str = "/equip body";
const WEAR_SET: &str = "/equipset 1";

fn app(stack: MenuStack) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let mut app = cs_input_lock_tests::gate_app(tx);
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<crate::view_native::AppPhase>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((ChatInputPlugin, MacroPlugins));
    app.world_mut()
        .resource_mut::<NextState<crate::view_native::AppPhase>>()
        .set(crate::view_native::AppPhase::InGame);
    app.update();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .equipped_refs[usize::from(BODY)] = Some(EquippedRef {
        container: 0,
        container_index: 1,
    });
    app.insert_resource(InputMode::Menu(stack));
    (app, rx)
}

fn equipment() -> MenuStack {
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Equipment);
    stack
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

fn open_slash(app: &mut App) {
    press(app, KeyCode::Slash, Key::Character("/".into()));
}

fn submit_line(app: &mut App, line: &str) {
    open_slash(app);
    type_after_slash(app, line);
}

/// Types the rest of `line` on an open slash line and sends it.
fn type_after_slash(app: &mut App, line: &str) {
    for c in line.chars().skip(1) {
        match c {
            ' ' => press(app, KeyCode::Space, Key::Space),
            c => press(app, KeyCode::KeyA, Key::Character(c.to_string().into())),
        }
    }
    press(app, KeyCode::Enter, Key::Enter);
}

fn feedback(app: &mut App) -> Vec<CommandFeedback> {
    app.world_mut()
        .resource_mut::<Messages<CommandFeedbackEmitted>>()
        .drain()
        .map(|CommandFeedbackEmitted(line)| line)
        .collect()
}

fn close_window_line() -> CommandFeedback {
    CommandFeedback::game_message(MessageResource::Errors, error_message::CLOSE_OPEN_WINDOW)
}

/// Stores a first set that empties the worn body slot.
fn store_body_removal_set(app: &mut App) {
    let mut set = EquipSet::blank(0);
    set.pieces[usize::from(BODY)] = SetPiece::Remove;
    let mut sets = EquipmentSets::default();
    sets.store(0, set);
    sets.stored_pages.insert(0);
    app.insert_resource(sets);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .equipped[usize::from(BODY)] = Some(1);
}

fn window(kind: MenuKind) -> MenuStack {
    let mut stack = MenuStack::root();
    stack.push(kind);
    stack
}

fn assert_window_stays(app: &App, kind: MenuKind) {
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("{kind:?}: the window stays up after the line");
    };
    assert_eq!(stack.current().map(|l| l.kind), Some(kind));
}

fn sent_equip(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> bool {
    std::iter::from_fn(|| rx.try_recv().ok()).any(|command| {
        matches!(
            command,
            AgentCommand::Equip { .. } | AgentCommand::EquipSet { .. }
        )
    })
}

#[test]
fn slash_opens_the_line_over_the_equipment_window() {
    let (mut app, _rx) = app(equipment());
    open_slash(&mut app);
    let mode = app.world().resource::<InputMode>();
    let InputMode::Chat(buffer) = mode else {
        panic!("the chat line did not open: {mode:?}");
    };
    assert_eq!(buffer.text, "/");
    assert!(mode.equipment_window_open(), "the window must stay up");
}

#[test]
fn escape_closes_only_the_line_over_the_equipment_window() {
    let (mut app, _rx) = app(equipment());
    open_slash(&mut app);
    for _ in 0..2 {
        press(&mut app, KeyCode::Escape, Key::Escape);
    }
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("Escape must return to the window");
    };
    assert_eq!(stack.current().map(|l| l.kind), Some(MenuKind::Equipment));
}

fn press_space(app: &mut App) {
    press(app, KeyCode::Space, Key::Space);
}

fn press_escape(app: &mut App) {
    press(app, KeyCode::Escape, Key::Escape);
}

/// The text of the open line, which must lie over the `kind` window.
fn line_over(app: &App, kind: MenuKind) -> String {
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("{kind:?}: the chat line did not open");
    };
    let Some(InputMode::Menu(stack)) = buffer.under_menu.as_deref() else {
        panic!("{kind:?}: the window must stay under the line");
    };
    assert_eq!(stack.current().map(|l| l.kind), Some(kind));
    buffer.text.clone()
}

#[test]
fn space_opens_an_empty_line_over_the_items_window_and_the_status_screen() {
    for kind in [MenuKind::Items, MenuKind::Status] {
        let (mut app, _rx) = app(window(kind));
        press_space(&mut app);
        assert_eq!(line_over(&app, kind), "");
        press_escape(&mut app);
        assert_window_stays(&app, kind);
    }
}

#[test]
fn slash_over_the_items_window_and_the_status_screen_takes_two_escapes_to_close() {
    for kind in [MenuKind::Items, MenuKind::Status] {
        let (mut app, _rx) = app(window(kind));
        open_slash(&mut app);
        assert_eq!(line_over(&app, kind), "/");
        press_escape(&mut app);
        assert_eq!(line_over(&app, kind), "");
        press_escape(&mut app);
        assert_window_stays(&app, kind);
    }
}

#[test]
fn a_typed_equip_over_the_equipment_window_is_refused() {
    let (mut app, mut rx) = app(equipment());
    submit_line(&mut app, REMOVE_BODY);
    assert_eq!(feedback(&mut app), [close_window_line()]);
    assert!(!sent_equip(&mut rx));
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(_)),
        "the window stays up after the line"
    );
}

#[test]
fn a_macro_equip_over_the_equipment_window_is_refused() {
    let (mut app, mut rx) = app(equipment());
    app.world_mut()
        .resource_mut::<MacroRun>()
        .start(&[REMOVE_BODY.to_string(), "/echo a".to_string()]);
    app.update();
    let lines = feedback(&mut app);
    assert_eq!(lines.first(), Some(&close_window_line()));
    assert_eq!(lines.len(), 2, "the macro runs on after the refusal");
    assert!(!sent_equip(&mut rx));
    assert!(app.world().resource::<InputMode>().equipment_window_open());
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(_)
    ));
}

#[test]
fn a_macro_equip_over_the_commands_menu_runs() {
    let (mut app, mut rx) = app(MenuStack::root());
    app.world_mut()
        .resource_mut::<MacroRun>()
        .start(&[REMOVE_BODY.to_string()]);
    app.update();
    assert!(!feedback(&mut app).contains(&close_window_line()));
    assert!(sent_equip(&mut rx));
}

fn run_macro_line(app: &mut App, line: &str) -> Vec<CommandFeedback> {
    app.world_mut()
        .resource_mut::<MacroRun>()
        .start(&[line.to_string()]);
    app.update();
    feedback(app)
}

#[test]
fn equipset_over_the_equipment_window_is_refused() {
    let (mut app, mut rx) = app(equipment());
    assert_eq!(
        run_macro_line(&mut app, "/equipset 1"),
        [close_window_line()]
    );
    assert!(!sent_equip(&mut rx));
    assert!(app.world().resource::<InputMode>().equipment_window_open());
}

#[test]
fn a_macro_equip_over_the_items_window_or_the_status_screen_is_refused() {
    for kind in [MenuKind::Items, MenuKind::Status] {
        let mut stack = MenuStack::root();
        stack.push(kind);
        let (mut app, mut rx) = app(stack);
        assert_eq!(
            run_macro_line(&mut app, REMOVE_BODY),
            [close_window_line()],
            "{kind:?}"
        );
        assert!(!sent_equip(&mut rx), "{kind:?}");
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("{kind:?}: the window stays up after the line");
        };
        assert_eq!(stack.current().map(|l| l.kind), Some(kind));
    }
}

#[test]
fn a_typed_equipset_over_the_items_window_or_the_status_screen_is_refused() {
    for kind in [MenuKind::Items, MenuKind::Status] {
        let (mut app, mut rx) = app(window(kind));
        store_body_removal_set(&mut app);
        submit_line(&mut app, WEAR_SET);
        assert_eq!(feedback(&mut app), [close_window_line()], "{kind:?}");
        assert!(!sent_equip(&mut rx), "{kind:?}");
        assert_window_stays(&app, kind);
    }
}

#[test]
fn a_macro_equipset_refused_by_a_window_runs_the_next_line() {
    for kind in [MenuKind::Items, MenuKind::Status] {
        let (mut app, mut rx) = app(window(kind));
        store_body_removal_set(&mut app);
        app.world_mut()
            .resource_mut::<MacroRun>()
            .start(&[WEAR_SET.to_string(), "/echo a".to_string()]);
        app.update();
        let lines = feedback(&mut app);
        assert_eq!(lines.first(), Some(&close_window_line()), "{kind:?}");
        assert_eq!(lines.len(), 2, "{kind:?}: the macro runs on");
        assert!(!sent_equip(&mut rx), "{kind:?}");
        assert_window_stays(&app, kind);
    }
}

#[test]
fn equipset_with_no_gear_window_open_wears_the_set_without_a_line() {
    let (mut app, mut rx) = app(MenuStack::root());
    store_body_removal_set(&mut app);
    assert!(run_macro_line(&mut app, WEAR_SET).is_empty());
    let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    assert!(
        matches!(sent[..], [AgentCommand::EquipSet { .. }]),
        "one request for the whole set: {sent:?}"
    );
}

#[test]
fn a_second_equipset_inside_the_hold_off_is_a_command_error() {
    let (mut app, mut rx) = app(MenuStack::root());
    app.init_resource::<Time<Real>>();
    store_body_removal_set(&mut app);
    assert!(run_macro_line(&mut app, WEAR_SET).is_empty());
    assert!(sent_equip(&mut rx));
    assert_eq!(
        run_macro_line(&mut app, WEAR_SET),
        [CommandFeedback::CommandError {
            echo: WEAR_SET.to_string()
        }]
    );
    assert!(!sent_equip(&mut rx));
}
