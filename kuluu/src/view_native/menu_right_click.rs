//! Right click cancels one menu level, like the cancel key. In the world it opens nothing; with a
//! target the release only drops it (`right_release_clears_target_system`).
//!
//! A middle release opens the main menu where the middle button does not walk.
//!
//! `MousePointer::right_clicked` owns the click versus drag classification. This plugin
//! only turns a click made while a menu is open into the cancel key the menu handlers
//! already read, so a right drag never cancels and camera drag stays with `MousePlugin`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_render::mouse::MouseButtonRoles;
use kuluu_render::{Action, Bindings, InputMode, MousePointer};

use super::gamepad_input::{emit_pad_key, gamepad_action_system, PadKeyEvent, PadPressed};

pub struct MenuRightClickCancelPlugin;

impl Plugin for MenuRightClickCancelPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>()
            .init_resource::<PadPressed>()
            .add_systems(
                PreUpdate,
                (menu_right_click_cancel_system, middle_release_menu_system)
                    .after(kuluu_render::mouse::collect_mouse_system)
                    .after(gamepad_action_system),
            );
    }
}

/// In Full and Compact 1 a middle release opens the main menu, with or without travel.
fn middle_release_menu_system(
    pointer: Res<MousePointer>,
    roles: Option<Res<MouseButtonRoles>>,
    mode: Res<InputMode>,
    mut pressed: ResMut<PadPressed>,
) {
    if pointer.middle_released
        && roles.is_some_and(|roles| *roles == MouseButtonRoles::LeftWalks)
        && matches!(*mode, InputMode::World)
    {
        pressed.fire(Action::OpenMenu);
    }
}

/// Emits the cancel key for a right click while a menu level is open. A click on the frame
/// the menu opened is ignored, because its press began before the menu existed.
fn menu_right_click_cancel_system(
    pointer: Res<MousePointer>,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut writer: MessageWriter<PadKeyEvent>,
    mut was_in_menu: Local<bool>,
) {
    let in_menu = matches!(*mode, InputMode::Menu(_));
    let opened_now = in_menu && !*was_in_menu;
    *was_in_menu = in_menu;
    if !pointer.right_clicked {
        return;
    }
    if !in_menu || opened_now {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    emit_pad_key(&mut writer, window, &bindings, Action::NavCancel);
}

#[cfg(test)]
mod tests {
    use bevy::input::mouse::MouseButtonInput;
    use bevy::input::ButtonState;
    use kuluu_render::input_mode::MenuStack;
    use kuluu_render::{MousePlugin, SceneState};

    use super::*;

    fn app(with_plugin: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<bevy::input::mouse::MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<bevy::input::mouse::MouseWheel>()
            .add_message::<CursorMoved>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .init_resource::<Bindings>()
            .add_message::<PadKeyEvent>()
            .add_plugins(MousePlugin);
        if with_plugin {
            app.add_plugins(MenuRightClickCancelPlugin);
        }
        app.world_mut().spawn(PrimaryWindow);
        app
    }

    fn open_menu(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
        app.update();
    }

    fn button(app: &mut App, state: ButtonState) {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state,
            window: Entity::PLACEHOLDER,
        });
    }

    fn cursor(app: &mut App, x: f32) {
        app.world_mut().write_message(CursorMoved {
            window: Entity::PLACEHOLDER,
            position: Vec2::new(x, 100.0),
            delta: None,
        });
    }

    fn cancels(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .filter(|event| event.0.key_code == KeyCode::Escape)
            .count()
    }

    #[test]
    fn release_is_a_click_only_when_held_and_not_dragged() {
        assert!(kuluu_render::mouse::is_click_release(true, false));
        assert!(!kuluu_render::mouse::is_click_release(true, true));
        assert!(!kuluu_render::mouse::is_click_release(false, false));
    }

    #[test]
    fn right_click_in_a_menu_emits_one_cancel() {
        let mut app = app(true);
        open_menu(&mut app);
        cursor(&mut app, 100.0);
        app.update();
        button(&mut app, ButtonState::Pressed);
        app.update();
        button(&mut app, ButtonState::Released);
        app.update();
        assert_eq!(cancels(&mut app), 1);
        app.update();
        assert_eq!(cancels(&mut app), 0, "the click lasts one frame");
    }

    #[test]
    fn right_drag_in_a_menu_does_not_cancel() {
        let mut app = app(true);
        open_menu(&mut app);
        cursor(&mut app, 100.0);
        app.update();
        button(&mut app, ButtonState::Pressed);
        app.update();
        cursor(&mut app, 160.0);
        app.update();
        button(&mut app, ButtonState::Released);
        app.update();
        assert_eq!(cancels(&mut app), 0);
        assert!(!app.world().resource::<MousePointer>().right_clicked);
    }

    #[test]
    fn right_release_in_the_world_opens_and_cancels_nothing() {
        let mut app = app(true);
        app.update();
        for drag_to in [100.0, 140.0, 260.0] {
            cursor(&mut app, 100.0);
            app.update();
            button(&mut app, ButtonState::Pressed);
            app.update();
            cursor(&mut app, drag_to);
            app.update();
            button(&mut app, ButtonState::Released);
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(app
                .world_mut()
                .resource_mut::<Messages<PadKeyEvent>>()
                .drain()
                .next()
                .is_none());
        }
    }

    #[test]
    fn middle_release_opens_the_menu_only_where_the_left_button_walks() {
        for (roles, opens) in [
            (MouseButtonRoles::LeftWalks, true),
            (MouseButtonRoles::MiddleWalks, false),
        ] {
            let mut app = app(true);
            app.insert_resource(roles);
            app.update();
            for state in [ButtonState::Pressed, ButtonState::Released] {
                app.world_mut().write_message(MouseButtonInput {
                    button: MouseButton::Middle,
                    state,
                    window: Entity::PLACEHOLDER,
                });
                app.update();
            }
            assert_eq!(
                app.world()
                    .resource::<PadPressed>()
                    .just_pressed(Action::OpenMenu),
                opens,
                "{roles:?}"
            );
        }
    }

    #[test]
    fn omitting_the_plugin_leaves_the_pointer_classification_alone() {
        let mut app = app(false);
        open_menu(&mut app);
        cursor(&mut app, 100.0);
        app.update();
        button(&mut app, ButtonState::Pressed);
        app.update();
        cursor(&mut app, 160.0);
        app.update();
        assert!(app.world().resource::<MousePointer>().right_dragged);
        button(&mut app, ButtonState::Released);
        app.update();
        assert_eq!(cancels(&mut app), 0);
    }
}
