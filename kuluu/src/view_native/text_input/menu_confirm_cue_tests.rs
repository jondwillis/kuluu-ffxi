//! What the confirm key tells the menu cues.

use super::cs_input_lock_tests::gate_app;
use super::*;
use kuluu_render::audio_state::{CursorRowState, MenuConfirmRecent, MenuCursorRow};

/// The confirm key in a menu reports the drawn cursor row to the menu cues. Escape reports none,
/// and a shop reports its own cues.
#[test]
fn a_menu_confirm_reports_the_drawn_cursor_row() {
    let dim = Some(CursorRowState::Dim);
    let reported = |mode: InputMode, key: Key| {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = gate_app(cmd_tx);
        let world = app.world_mut();
        *world.resource_mut::<InputMode>() = mode;
        world.insert_resource(MenuCursorRow(dim));
        world.init_resource::<MenuConfirmRecent>();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        let mut recent = app.world_mut().resource_mut::<MenuConfirmRecent>();
        recent.step();
        recent.step().unanswered
    };
    let status = || InputMode::Menu(MenuStack::direct(MenuKind::Status));
    assert_eq!(reported(status(), Key::Enter), dim);
    assert_eq!(reported(InputMode::Shop, Key::Enter), None);
    assert_eq!(reported(status(), Key::Escape), None);
}
