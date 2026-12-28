//! Hint text that names an input, such as "+ : Sort".
//!
//! The reference prints a fixed "+" whatever the keyboard size or pad
//! (docs/window-key-hint-reference-20261228.json), and so does a client without
//! [`LiveInputHintsPlugin`]. The plugin is an enhancement: it names the key or the pad button
//! that does the action, for the device used last.

use bevy::input::gamepad::{Gamepad, GamepadButton, GamepadConnectionEvent};
use bevy::input::{ButtonInput, InputSystems};
use bevy::prelude::*;

use crate::keybinds::{pad_button_label, Action, Bindings, PadAction, PadBindings};

/// The input names that hints print. `None` is an input with no key or button.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputHints {
    /// Whether the names are pad buttons.
    pub pad: bool,
    /// Moves the focus to a window's Options box.
    pub window: Option<&'static str>,
    /// Turns the page of the main menu.
    pub menu_page: Option<&'static str>,
    pub confirm: Option<&'static str>,
    pub cancel: Option<&'static str>,
    /// The launcher screens' second function. It does not follow the key bindings.
    pub launcher_second: Option<&'static str>,
}

impl Default for InputHints {
    fn default() -> Self {
        Self {
            pad: false,
            window: Some("+"),
            menu_page: Some("-"),
            confirm: Some("Enter"),
            cancel: Some("Esc"),
            launcher_second: Some("+"),
        }
    }
}

impl InputHints {
    fn keyboard(bindings: &Bindings) -> Self {
        Self {
            window: bindings.hint_glyph(Action::SelectActiveWindow),
            ..Self::default()
        }
    }

    /// The launcher gives its second function to the North button unless Confirm or Cancel has it.
    fn gamepad(bindings: &PadBindings) -> Self {
        let name = |action| bindings.button(action).map(pad_button_label);
        let second = GamepadButton::North;
        let taken = [PadAction::Confirm, PadAction::Cancel]
            .into_iter()
            .any(|action| bindings.button(action) == Some(second));
        Self {
            pad: true,
            window: name(PadAction::ActiveWindow),
            menu_page: name(PadAction::MainMenu),
            confirm: name(PadAction::Confirm),
            cancel: name(PadAction::Cancel),
            launcher_second: (!taken).then(|| pad_button_label(second)),
        }
    }

    /// The window key's hint line: "+ :Sort", or the label alone when no input does it.
    pub fn window_line(&self, separator: &str, label: &str) -> String {
        named(self.window, separator, label)
    }
}

fn named(name: Option<&str>, separator: &str, label: &str) -> String {
    match name {
        Some(name) => format!("{name}{separator}{label}"),
        None => label.to_owned(),
    }
}

/// A text that names an input. Spawn it with [`HintText::fixed`] as its text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HintText {
    /// The window key, " : " and the label.
    Window(&'static str),
    /// The window key, " :" and the label.
    WindowTight(&'static str),
    /// The input that turns the main menu's page, " : " and the label.
    MenuPage(&'static str),
    /// The launcher's second function, " : " and the label.
    LauncherSecond(&'static str),
    /// The launcher's second function as "+ Key" or "Y Button".
    LauncherSecondName,
    /// A keyboard sentence, and the pad sentence that ends with what Cancel does.
    LauncherForm {
        keyboard: &'static str,
        pad_cancel: &'static str,
    },
}

impl HintText {
    pub fn line(self, hints: &InputHints) -> String {
        let second = |separator, label| named(hints.launcher_second, separator, label);
        match self {
            Self::Window(label) => hints.window_line(" : ", label),
            Self::WindowTight(label) => hints.window_line(" :", label),
            Self::MenuPage(label) => named(hints.menu_page, " : ", label),
            Self::LauncherSecond(label) => second(" : ", label),
            Self::LauncherSecondName => second(" ", if hints.pad { "Button" } else { "Key" }),
            Self::LauncherForm {
                keyboard,
                pad_cancel,
            } => match hints.cancel {
                Some(name) if hints.pad => {
                    format!("The D-pad moves between fields. {name} {pad_cancel}")
                }
                _ => keyboard.to_owned(),
            },
        }
    }

    /// The text without [`LiveInputHintsPlugin`].
    pub fn fixed(self) -> String {
        self.line(&InputHints::default())
    }
}

/// Keeps [`InputHints`] and every [`HintText`] on the device used last.
pub struct LiveInputHintsPlugin;

impl Plugin for LiveInputHintsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputHints>()
            .init_resource::<PadInUse>()
            .add_message::<GamepadConnectionEvent>()
            .add_systems(
                PreUpdate,
                (track_device, name_inputs).chain().after(InputSystems),
            )
            .add_systems(PostUpdate, write_hints.before(bevy::ui::UiSystems::Content));
    }
}

#[derive(Resource, Debug, Default, PartialEq, Eq)]
struct PadInUse(bool);

/// How far a stick moves before the pad counts as in use. Drift at rest stays under it.
const STICK_IN_USE: f32 = 0.5;

fn track_device(
    pads: Query<&Gamepad>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut connections: MessageReader<GamepadConnectionEvent>,
    mut in_use: ResMut<PadInUse>,
) {
    let disconnected = connections.read().any(|event| event.disconnected());
    let pad = pads.iter().any(|pad| {
        pad.get_just_pressed().next().is_some()
            || pad.left_stick().length() > STICK_IN_USE
            || pad.right_stick().length() > STICK_IN_USE
    });
    let key = keys.is_some_and(|keys| keys.get_just_pressed().next().is_some());
    if pad {
        in_use.set_if_neq(PadInUse(true));
    } else if key || (disconnected && pads.is_empty()) {
        in_use.set_if_neq(PadInUse(false));
    }
}

fn name_inputs(
    in_use: Res<PadInUse>,
    keys: Option<Res<Bindings>>,
    pad: Option<Res<PadBindings>>,
    mut hints: ResMut<InputHints>,
) {
    let named = match (in_use.0, keys, pad) {
        (true, _, Some(pad)) => InputHints::gamepad(&pad),
        (_, Some(keys), _) => InputHints::keyboard(&keys),
        _ => InputHints::default(),
    };
    hints.set_if_neq(named);
}

fn write_hints(
    hints: Res<InputHints>,
    added: Query<(), Added<HintText>>,
    mut texts: Query<(Ref<HintText>, &mut Text), Without<TextSpan>>,
    mut spans: Query<(Ref<HintText>, &mut TextSpan)>,
) {
    let renamed = hints.is_changed();
    if !renamed && added.is_empty() {
        return;
    }
    for (hint, mut text) in &mut texts {
        if renamed || hint.is_added() {
            text.set_if_neq(Text(hint.line(&hints)));
        }
    }
    for (hint, mut span) in &mut spans {
        if renamed || hint.is_added() {
            let line = hint.line(&hints);
            if span.0 != line {
                span.0 = line;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::KeyCode;

    use super::*;
    use crate::keybinds::{KeyBind, Preset};

    const SORT: HintText = HintText::Window("Sort");

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(Preset::Compact2.bindings())
            .insert_resource(PadBindings::retail())
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(LiveInputHintsPlugin);
        let line = app.world_mut().spawn((SORT, Text(SORT.fixed()))).id();
        (app, line)
    }

    fn text(app: &App, line: Entity) -> &str {
        &app.world().get::<Text>(line).unwrap().0
    }

    fn press_key(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyW);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn move_stick(app: &mut App) -> Entity {
        let mut pad = Gamepad::default();
        pad.analog_mut()
            .set(bevy::input::gamepad::GamepadAxis::LeftStickX, 1.0);
        let pad = app.world_mut().spawn(pad).id();
        app.update();
        pad
    }

    #[test]
    fn without_the_plugin_the_hints_read_as_the_reference_prints_them() {
        assert_eq!(SORT.fixed(), "+ : Sort");
        assert_eq!(HintText::WindowTight("Sort").fixed(), "+ :Sort");
        assert_eq!(
            HintText::LauncherSecond("Settings Management").fixed(),
            "+ : Settings Management"
        );
        assert_eq!(HintText::LauncherSecondName.fixed(), "+ Key");
        assert_eq!(HintText::MenuPage("page").fixed(), "- : page");
    }

    #[test]
    fn a_hint_follows_the_device_used_last() {
        let (mut app, line) = app();
        app.update();
        assert_eq!(text(&app, line), "F : Sort");
        let pad = move_stick(&mut app);
        assert_eq!(text(&app, line), "Y : Sort");
        app.world_mut().despawn(pad);
        app.update();
        assert_eq!(
            text(&app, line),
            "Y : Sort",
            "an idle device changes nothing"
        );
        press_key(&mut app);
        assert_eq!(text(&app, line), "F : Sort");
    }

    #[test]
    fn a_hint_follows_a_new_binding() {
        let (mut app, line) = app();
        app.world_mut()
            .resource_mut::<Bindings>()
            .insert(Action::SelectActiveWindow, KeyBind::new(KeyCode::NumpadAdd));
        app.update();
        assert_eq!(text(&app, line), "+ : Sort");
        move_stick(&mut app);
        let mut pad = app.world_mut().resource_mut::<PadBindings>();
        pad.set(PadAction::ActiveWindow, Some(GamepadButton::West));
        app.update();
        assert_eq!(text(&app, line), "X : Sort");
        app.world_mut()
            .resource_mut::<PadBindings>()
            .set(PadAction::ActiveWindow, None);
        app.update();
        assert_eq!(text(&app, line), "Sort");
    }

    #[test]
    fn a_line_spawned_later_and_a_span_take_the_current_name() {
        let (mut app, _) = app();
        move_stick(&mut app);
        let late = app.world_mut().spawn((SORT, Text(SORT.fixed()))).id();
        let name = HintText::LauncherSecondName;
        let span = app.world_mut().spawn((name, TextSpan(name.fixed()))).id();
        app.update();
        assert_eq!(text(&app, late), "Y : Sort");
        assert_eq!(app.world().get::<TextSpan>(span).unwrap().0, "Y Button");
    }

    #[test]
    fn a_form_hint_names_the_pad_only_in_use() {
        let form = HintText::LauncherForm {
            keyboard: "Tab cycles fields. Esc cancels.",
            pad_cancel: "cancels.",
        };
        assert_eq!(form.fixed(), "Tab cycles fields. Esc cancels.");
        assert_eq!(
            form.line(&InputHints::gamepad(&PadBindings::retail())),
            "The D-pad moves between fields. B cancels."
        );
    }
}
