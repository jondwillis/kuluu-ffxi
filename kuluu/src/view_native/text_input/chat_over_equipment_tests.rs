//! The chat line with the Equipment window open (kuluu-next-1yjl.107).

use super::*;
use bevy::input::keyboard::KeyCode;
use kuluu_snapshot::EquippedRef;

const BODY: u8 = 5;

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
