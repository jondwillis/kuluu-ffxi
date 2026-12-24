//! A held confirm or cancel key answers once; held direction keys keep
//! repeating at the rate the operating system sends.

use bevy::ecs::message::MessageMutator;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::{Action, Bindings, InputMode, SceneState};

use crate::view_native::AppPhase;

/// Owns the key-repeat rule for confirm and cancel across every in-game key
/// owner, so no window has to test the repeat flag itself. The reference moves
/// a menu one level for an Enter held 1.5 s.
pub struct MenuKeyRepeatPlugin;

impl Plugin for MenuKeyRepeatPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            drop_repeated_confirm_cancel
                .after(bevy::input::InputSystems)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Turns a repeated confirm or cancel press into a release, which every key
/// owner skips. It runs after [`bevy::input::InputSystems`], so the held state
/// still reads the key as down. The chat line and an event's text entry keep
/// their repeats.
pub(super) fn drop_repeated_confirm_cancel(
    mut events: MessageMutator<KeyboardInput>,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    scene_state: Res<SceneState>,
) {
    let text_entry = matches!(*mode, InputMode::Chat(_))
        || scene_state
            .snapshot
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.text_entry);
    for event in events.read() {
        if !text_entry
            && event.repeat
            && (bindings.matches_logical(Action::NavConfirm, &event.logical_key)
                || bindings.matches_logical(Action::NavCancel, &event.logical_key))
        {
            event.state = ButtonState::Released;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::Key;
    use kuluu_render::hud::menu::{entry_label, DynamicMenu, CONFIG_ADVANCED};
    use kuluu_render::{MenuKind, MenuStack};

    use super::*;

    fn categories_app() -> App {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.add_plugins((
            bevy::state::app::StatesPlugin,
            super::super::settings_menu::SettingsMenuPlugin,
        ))
        .init_state::<AppPhase>()
        .add_systems(PreUpdate, drop_repeated_confirm_cancel);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        let dynamic = DynamicMenu::default();
        let advanced = (0..32)
            .find(|&i| entry_label(MenuKind::ConfigCategories, i, &dynamic) == CONFIG_ADVANCED)
            .expect("Advanced row");
        let mut stack = MenuStack::root();
        stack.push(MenuKind::ConfigCategories);
        stack.current_mut().unwrap().cursor = advanced;
        app.insert_resource(InputMode::Menu(stack));
        app
    }

    fn send(app: &mut App, key_code: KeyCode, logical_key: Key, repeat: bool) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code,
                logical_key,
                state: ButtonState::Pressed,
                text: None,
                repeat,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn top(app: &App) -> (usize, MenuKind, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the menu closed");
        };
        let level = stack.current().unwrap();
        (stack.levels.len(), level.kind, level.cursor)
    }

    #[test]
    fn a_repeated_confirm_moves_no_menu_level() {
        let mut app = categories_app();
        let before = top(&app);
        send(&mut app, KeyCode::Enter, Key::Enter, true);
        assert_eq!(top(&app), before);
        send(&mut app, KeyCode::Enter, Key::Enter, false);
        assert_eq!(top(&app).1, MenuKind::Config);
    }

    #[test]
    fn a_repeated_cancel_moves_no_menu_level() {
        let mut app = categories_app();
        let before = top(&app);
        send(&mut app, KeyCode::Escape, Key::Escape, true);
        assert_eq!(top(&app), before);
        send(&mut app, KeyCode::Escape, Key::Escape, false);
        assert_eq!(top(&app).0, before.0 - 1);
    }

    #[test]
    fn a_repeated_direction_key_still_moves_the_cursor() {
        let mut app = categories_app();
        let before = top(&app);
        send(&mut app, KeyCode::ArrowUp, Key::ArrowUp, true);
        assert_ne!(top(&app).2, before.2);
    }
}
