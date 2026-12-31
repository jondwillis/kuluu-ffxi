//! What the mouse buttons and the wheel send to the open window as keys
//! (docs/charts/input-window-pointer.md).
//!
//! Right click cancels one menu level or window, like the cancel key. In the world it opens nothing;
//! with a target the release only drops it (`right_release_clears_target_system`).
//!
//! A middle release opens the main menu where the middle button does not walk.
//!
//! A left release turns an event message page, wherever the pointer is. The wheel moves the cursor
//! of an event choice list by one row for each notch.
//!
//! `MousePointer::right_clicked` owns the click versus drag classification. This plugin
//! only turns a click made while a window is open into the cancel key the window handlers
//! already read, so a right drag never cancels and camera drag stays with `MousePlugin`.

use bevy::ecs::message::MessageCursor;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::hover::Hovered;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::input_mode::MenuKind;
use kuluu_render::mouse::MouseButtonRoles;
use kuluu_render::{Action, Bindings, InputMode, MousePointer, SceneState};

use super::gamepad_input::{emit_pad_key, gamepad_action_system, PadKeyEvent, PadPressed};

pub struct MenuRightClickCancelPlugin;

impl Plugin for MenuRightClickCancelPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>()
            .init_resource::<PadPressed>()
            .add_systems(
                PreUpdate,
                (
                    menu_right_click_cancel_system,
                    middle_release_menu_system,
                    event_window_pointer_system,
                )
                    .after(kuluu_render::mouse::collect_mouse_system)
                    .after(gamepad_action_system),
            )
            .add_systems(
                PreUpdate,
                refuse_empty_release_system
                    .after(kuluu_render::mouse::collect_mouse_system)
                    .after(PickingSystems::Last),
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

/// Whether a window takes the cancel key in this mode.
fn window_has_keys(mode: &InputMode) -> bool {
    match mode {
        InputMode::Menu(_)
        | InputMode::Trade
        | InputMode::Dialog(_)
        | InputMode::GmTell(_)
        | InputMode::DeliveryBox
        | InputMode::Check
        | InputMode::Bazaar
        | InputMode::Auction
        | InputMode::Shop => true,
        InputMode::World
        | InputMode::Chat(_)
        | InputMode::PassiveCursor(_)
        | InputMode::SubTarget(_) => false,
    }
}

/// What an open event window does with the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventWindow {
    Page,
    Choices,
}

impl EventWindow {
    fn of(mode: &InputMode, scene: &SceneState) -> Option<Self> {
        if !matches!(mode, InputMode::Dialog(_)) {
            return None;
        }
        let dialog = scene.snapshot.dialog.as_ref().filter(|d| !d.text_entry)?;
        Some(if dialog.choices.is_empty() {
            Self::Page
        } else {
            Self::Choices
        })
    }
}

/// Whether a left release on no control of the window with the keys is refused. The world has no
/// such window, and the reference turns the sound off for the full log, a message page and the
/// map.
fn refuses_empty_release(mode: &InputMode, scene: Option<&SceneState>) -> bool {
    match mode {
        InputMode::Dialog(_) => scene
            .and_then(|scene| EventWindow::of(mode, scene))
            .is_some_and(|window| window == EventWindow::Choices),
        InputMode::Menu(stack) => {
            stack.log_focus.is_none()
                && !stack
                    .current()
                    .is_some_and(|level| matches!(level.kind, MenuKind::Map))
        }
        mode => window_has_keys(mode),
    }
}

/// Sounds a left release that no control takes.
fn refuse_empty_release_system(
    (pointer, mode, scene): (Res<MousePointer>, Res<InputMode>, Option<Res<SceneState>>),
    bars: Option<Res<ScrollGripDrag>>,
    controls: Query<&Hovered>,
    mut was_down: Local<bool>,
    cues: Option<ResMut<Messages<MenuCue>>>,
) {
    let released = std::mem::replace(&mut *was_down, pointer.left) && !pointer.left;
    if !released
        || !refuses_empty_release(&mode, scene.as_deref())
        || bars.is_some_and(|bars| bars.bar_has_press())
        || controls.iter().any(|hovered| hovered.0)
    {
        return;
    }
    if let Some(mut cues) = cues {
        cues.write(MenuCue::Refuse);
    }
}

/// Trackpad travel that counts as one wheel notch.
const WHEEL_PIXELS_PER_NOTCH: f32 = 32.0;

/// Turns a message page on a left release and steps a choice list by the wheel. A page that opened
/// after the press keeps that release.
fn event_window_pointer_system(
    (pointer, mode, scene): (Res<MousePointer>, Res<InputMode>, Option<Res<SceneState>>),
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    wheel: Option<Res<Messages<MouseWheel>>>,
    mut wheel_cursor: Local<MessageCursor<MouseWheel>>,
    mut carry: Local<f32>,
    mut pressed_on_page: Local<bool>,
    mut was_down: Local<bool>,
    mut writer: MessageWriter<PadKeyEvent>,
) {
    let turned: f32 = wheel.as_deref().map_or(0.0, |wheel| {
        wheel_cursor
            .read(wheel)
            .map(|event| match event.unit {
                MouseScrollUnit::Line => event.y,
                MouseScrollUnit::Pixel => event.y / WHEEL_PIXELS_PER_NOTCH,
            })
            .sum()
    });
    let window = scene.and_then(|scene| EventWindow::of(&mode, &scene));
    let was_down = std::mem::replace(&mut *was_down, pointer.left);
    if pointer.left && !was_down {
        *pressed_on_page = window == Some(EventWindow::Page);
    }
    let released = was_down && !pointer.left && std::mem::take(&mut *pressed_on_page);
    let Ok(primary) = windows.single() else {
        return;
    };
    match window {
        Some(EventWindow::Page) if released => {
            emit_pad_key(&mut writer, primary, &bindings, Action::NavConfirm);
        }
        Some(EventWindow::Choices) => {
            let total = *carry + turned;
            *carry = total.fract();
            let action = if total > 0.0 {
                Action::NavUp
            } else {
                Action::NavDown
            };
            for _ in 0..total.abs().trunc() as usize {
                emit_pad_key(&mut writer, primary, &bindings, action);
            }
        }
        _ => *carry = 0.0,
    }
}

/// Emits the cancel key for a right click while a window is open. A click on the frame
/// the window opened is ignored, because its press began before the window existed.
fn menu_right_click_cancel_system(
    pointer: Res<MousePointer>,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut writer: MessageWriter<PadKeyEvent>,
    mut had_window: Local<bool>,
) {
    let has_window = window_has_keys(&mode);
    let had_window = std::mem::replace(&mut *had_window, has_window);
    let opened_now = has_window && !had_window;
    if !pointer.right_clicked {
        return;
    }
    if !has_window || opened_now {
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

    /// The keys that the plugin sent, in order.
    fn sent(app: &mut App) -> Vec<KeyCode> {
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .map(|event| event.0.key_code)
            .collect()
    }

    fn open_event(app: &mut App, choices: &[&str]) {
        let dialog = kuluu_snapshot::DialogState {
            choices: choices.iter().map(|choice| choice.to_string()).collect(),
            ..Default::default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(dialog);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(Default::default());
        app.update();
    }

    fn left(app: &mut App, state: ButtonState) {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn turn_wheel(app: &mut App, notches: f32) {
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: notches,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
        app.update();
    }

    #[test]
    fn a_left_release_turns_a_message_page_and_answers_no_choice_list() {
        let mut app = app(true);
        open_event(&mut app, &[]);
        left(&mut app, ButtonState::Pressed);
        assert!(sent(&mut app).is_empty());
        left(&mut app, ButtonState::Released);
        assert_eq!(sent(&mut app).len(), 1);
        open_event(&mut app, &["Yes", "No"]);
        left(&mut app, ButtonState::Pressed);
        left(&mut app, ButtonState::Released);
        assert!(sent(&mut app).is_empty());
    }

    #[test]
    fn a_left_release_on_no_control_is_refused_only_in_a_window() {
        let refused = |mode: InputMode, choices: &[&str], hovered: bool| {
            let mut app = app(true);
            app.add_message::<MenuCue>();
            if matches!(mode, InputMode::Dialog(_)) {
                open_event(&mut app, choices);
            } else {
                *app.world_mut().resource_mut::<InputMode>() = mode;
            }
            app.world_mut().spawn(Hovered(hovered));
            left(&mut app, ButtonState::Pressed);
            left(&mut app, ButtonState::Released);
            let mut cues = app.world_mut().resource_mut::<Messages<MenuCue>>();
            cues.drain().filter(|cue| *cue == MenuCue::Refuse).count()
        };
        let event = || InputMode::Dialog(Default::default());
        assert_eq!(refused(InputMode::Shop, &[], false), 1);
        assert_eq!(refused(event(), &["Yes", "No"], false), 1);
        assert_eq!(refused(InputMode::Shop, &[], true), 0);
        assert_eq!(refused(event(), &[], false), 0);
        assert_eq!(refused(InputMode::World, &[], false), 0);
    }

    #[test]
    fn the_wheel_steps_an_event_choice_list_by_a_row_for_each_notch() {
        let mut app = app(true);
        turn_wheel(&mut app, -1.0);
        assert!(sent(&mut app).is_empty());
        open_event(&mut app, &["Yes", "No"]);
        turn_wheel(&mut app, -2.0);
        let down = sent(&mut app);
        assert_eq!(down.len(), 2);
        turn_wheel(&mut app, 1.0);
        let up = sent(&mut app);
        assert_eq!(up.len(), 1);
        assert_ne!(up[0], down[0]);
    }

    #[test]
    fn right_click_cancels_each_window_that_reads_its_own_keys() {
        for mode in [
            InputMode::Trade,
            InputMode::Shop,
            InputMode::Auction,
            InputMode::Bazaar,
            InputMode::Check,
            InputMode::DeliveryBox,
        ] {
            let mut app = app(true);
            *app.world_mut().resource_mut::<InputMode>() = mode;
            app.update();
            button(&mut app, ButtonState::Pressed);
            app.update();
            button(&mut app, ButtonState::Released);
            app.update();
            assert_eq!(cancels(&mut app), 1);
        }
    }

    #[test]
    fn a_right_release_on_the_frame_a_window_opens_again_cancels_nothing() {
        let mut app = app(true);
        for mode in [InputMode::Shop, InputMode::World] {
            *app.world_mut().resource_mut::<InputMode>() = mode;
            app.update();
        }
        button(&mut app, ButtonState::Pressed);
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Shop;
        button(&mut app, ButtonState::Released);
        app.update();
        assert_eq!(cancels(&mut app), 0);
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
