//! A held confirm or cancel key answers once. In a menu a held direction key repeats on the
//! clock the pad uses, in place of the operating system's rate; text entry keeps that rate.

use bevy::ecs::message::MessageMutator;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::hud::death_prompt::is_dead;
use kuluu_render::hud::macro_editor::MacroEditDraft;
use kuluu_render::hud::trade::TradeState;
use kuluu_render::{Action, Bindings, InputMode, SceneState};

use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::held_repeat::{FrameClock, Repeat};
use crate::view_native::input::MenuTextFocus;
use crate::view_native::AppPhase;

/// Owns the key-repeat rule across every in-game key owner, so no window has to
/// test the repeat flag itself. The reference moves a menu one level for an Enter
/// held 1.5 s, and repeats a held direction on its own frame clock.
pub struct MenuKeyRepeatPlugin;

impl Plugin for MenuKeyRepeatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>().add_systems(
            PreUpdate,
            (drop_repeated_confirm_cancel, repeat_menu_directions)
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
    let text_entry = typing_a_line(&mode, &scene_state);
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

/// The chat line or an event's text entry has the keys.
fn typing_a_line(mode: &InputMode, scene_state: &SceneState) -> bool {
    matches!(mode, InputMode::Chat(_))
        || scene_state
            .snapshot
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.text_entry)
}

fn is_direction(bindings: &Bindings, key: &Key) -> bool {
    [
        Action::NavUp,
        Action::NavDown,
        Action::NavLeft,
        Action::NavRight,
    ]
    .into_iter()
    .any(|action| bindings.matches_logical(action, key))
}

/// A held direction key and its own repeat clock.
struct HeldDirection {
    key_code: KeyCode,
    logical_key: Key,
    window: Entity,
    clock: Repeat,
    /// The press frame: the real press event moves the cursor then.
    fresh: bool,
}

/// While a menu has the keys, drops the operating system's direction repeats and sends
/// its own on [`Repeat`]. They travel as [`PadKeyEvent`], which `ButtonInput` never reads.
fn repeat_menu_directions(
    mut events: MessageMutator<KeyboardInput>,
    mut repeats: MessageWriter<PadKeyEvent>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    scene_state: Res<SceneState>,
    trade: Option<Res<TradeState>>,
    macro_draft: Option<Res<MacroEditDraft>>,
    text_focus: Option<Res<MenuTextFocus>>,
    clock: FrameClock,
    mut held: Local<Vec<HeldDirection>>,
    mut carry: Local<f32>,
) {
    let text_entry = typing_a_line(&mode, &scene_state)
        || macro_draft.is_some_and(|draft| draft.editing.is_some())
        || text_focus.is_some_and(|focus| focus.0);
    // The trade pane and the K.O. prompts take the keys in World mode.
    let in_menu = !text_entry
        && (!matches!(*mode, InputMode::World)
            || trade.is_some_and(|trade| trade.open)
            || is_dead(&scene_state));
    for event in events.read() {
        if event.state != ButtonState::Pressed || !is_direction(&bindings, &event.logical_key) {
            continue;
        }
        if !event.repeat {
            held.retain(|h| h.key_code != event.key_code);
            held.push(HeldDirection {
                key_code: event.key_code,
                logical_key: event.logical_key.clone(),
                window: event.window,
                clock: Repeat::default(),
                fresh: true,
            });
        } else if in_menu {
            event.state = ButtonState::Released;
        }
    }
    let ticks = clock.ticks(&mut carry);
    held.retain(|h| keys.as_ref().is_some_and(|keys| keys.pressed(h.key_code)));
    for direction in held.iter_mut() {
        let fire = direction.clock.step(true, ticks);
        if std::mem::take(&mut direction.fresh) || !fire || !in_menu {
            continue;
        }
        repeats.write(PadKeyEvent(KeyboardInput {
            key_code: direction.key_code,
            logical_key: direction.logical_key.clone(),
            state: ButtonState::Pressed,
            text: None,
            repeat: true,
            window: direction.window,
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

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

    fn repeat_app(mode: InputMode) -> App {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Real>>()
            .init_resource::<SceneState>()
            .insert_resource(Bindings::default())
            .insert_resource(mode)
            .add_systems(Update, repeat_menu_directions);
        app
    }

    /// Holds Down for `frames` frames of 1/30 s and returns the frames that repeated.
    fn repeated_frames(app: &mut App, frames: usize) -> Vec<usize> {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        let mut cursor = app
            .world()
            .resource::<Messages<PadKeyEvent>>()
            .get_cursor_current();
        let mut repeated = Vec::new();
        for frame in 0..frames {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs_f32(1.0 / 30.0));
            if frame == 0 {
                send(app, KeyCode::ArrowDown, Key::ArrowDown, false);
            } else {
                app.update();
            }
            let messages = app.world().resource::<Messages<PadKeyEvent>>();
            if cursor.read(messages).count() > 0 {
                repeated.push(frame);
            }
        }
        repeated
    }

    #[test]
    fn a_held_arrow_in_a_menu_repeats_on_the_pad_clock_until_release() {
        let mut app = repeat_app(InputMode::Menu(MenuStack::root()));
        assert_eq!(repeated_frames(&mut app, 14), [9, 11, 13]);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::ArrowDown);
        let cursor = app
            .world()
            .resource::<Messages<PadKeyEvent>>()
            .get_cursor_current();
        app.update();
        app.update();
        let messages = app.world().resource::<Messages<PadKeyEvent>>();
        assert_eq!(cursor.clone().read(messages).count(), 0);
    }

    #[test]
    fn a_held_arrow_outside_a_menu_is_left_to_the_system_rate() {
        let mut app = repeat_app(InputMode::World);
        assert_eq!(repeated_frames(&mut app, 14), Vec::<usize>::new());
    }
}
