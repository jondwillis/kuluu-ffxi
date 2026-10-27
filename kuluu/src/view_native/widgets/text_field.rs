use bevy::feathers::focus::FocusIndicator;
use bevy::feathers::theme::ThemeBackgroundColor;
use bevy::feathers::tokens;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::ButtonInput;
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{FocusedInput, InputFocus};
use bevy::prelude::*;
use bevy::ui_widgets::ValueChange;

#[derive(Component, Default, Debug, Clone)]
pub struct TextField {
    pub value: String,
    pub placeholder: String,

    pub mask: bool,

    pub cursor: usize,

    pub submit_on_enter: bool,
}

/// Set only by the gamepad path (`LauncherFocusMode::TextEntry`); a keyboard
/// types into any focused field regardless.
#[derive(Component)]
pub struct TextEntryActive;

#[derive(Component, Debug, Clone, Copy)]
pub struct TextFieldDisplay {
    pub owner: Entity,
}

#[derive(EntityEvent, Debug, Clone)]
pub struct TextFieldSubmitted {
    #[event_target]
    pub entity: Entity,
}

#[derive(Default)]
pub struct TextFieldProps {
    pub initial: String,
    pub placeholder: String,
    pub mask: bool,
    pub submit_on_enter: bool,

    pub width: Option<Val>,
}

pub fn text_field(props: TextFieldProps) -> impl Bundle {
    let width = props.width.unwrap_or(Val::Percent(100.0));
    let cursor = props.initial.len();
    (
        TextField {
            value: props.initial,
            placeholder: props.placeholder,
            mask: props.mask,
            cursor,
            submit_on_enter: props.submit_on_enter,
        },
        Node {
            width,
            height: Val::Px(28.0),
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BorderColor::all(FIELD_BORDER_IDLE),
        ThemeBackgroundColor(tokens::BUTTON_BG),
        TabIndex(0),
        FocusIndicator,
    )
}

const FIELD_BORDER_IDLE: Color = Color::srgb(0.25, 0.25, 0.28);
const FIELD_BORDER_FOCUSED: Color = Color::srgb(0.36, 0.62, 1.0);
const FIELD_BORDER_EDITING: Color = Color::srgb(0.30, 0.90, 0.72);

fn border_color_for(focused: bool, editing: bool) -> Color {
    match (focused, editing) {
        (true, true) => FIELD_BORDER_EDITING,
        (true, false) => FIELD_BORDER_FOCUSED,
        _ => FIELD_BORDER_IDLE,
    }
}

pub struct TextFieldPlugin;

impl Plugin for TextFieldPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(text_field_on_key)
            .add_systems(Update, (sync_display, sync_focus_border));
    }
}

fn text_field_on_key(
    mut ev: On<FocusedInput<KeyboardInput>>,
    mut q: Query<&mut TextField>,
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
) {
    let Ok(mut field) = q.get_mut(ev.focused_entity) else {
        return;
    };
    let input = &ev.event().input;
    if input.state != ButtonState::Pressed {
        return;
    }

    if matches!(input.key_code, KeyCode::Tab) {
        return;
    }

    let cmd_or_ctrl = keys.pressed(KeyCode::SuperLeft)
        || keys.pressed(KeyCode::SuperRight)
        || keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight);
    if cmd_or_ctrl {
        match input.key_code {
            KeyCode::KeyV => {
                let pasted = match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::warn!(error = %e, "text_field: clipboard read failed");
                        ev.propagate(false);
                        return;
                    }
                };
                let sanitized: String = pasted.chars().filter(|c| !c.is_control()).collect();
                if !sanitized.is_empty() {
                    let cur = field.cursor;
                    field.value.insert_str(cur, &sanitized);
                    field.cursor = cur + sanitized.len();
                    let value = field.value.clone();
                    commands.trigger(ValueChange {
                        source: ev.focused_entity,
                        value,
                        is_final: false,
                    });
                }
                ev.propagate(false);
                return;
            }
            KeyCode::KeyC if !field.mask => {
                let payload = field.value.clone();
                if let Err(e) = arboard::Clipboard::new().and_then(|mut cb| cb.set_text(payload)) {
                    tracing::warn!(error = %e, "text_field: clipboard write failed");
                }
                ev.propagate(false);
                return;
            }
            _ => {}
        }
    }

    let mut mutated = false;
    match input.key_code {
        KeyCode::ArrowLeft => {
            field.cursor = prev_grapheme(&field.value, field.cursor);
            ev.propagate(false);
        }
        KeyCode::ArrowRight => {
            field.cursor = next_grapheme(&field.value, field.cursor);
            ev.propagate(false);
        }
        KeyCode::Home => {
            field.cursor = 0;
            ev.propagate(false);
        }
        KeyCode::End => {
            field.cursor = field.value.len();
            ev.propagate(false);
        }
        KeyCode::Backspace => {
            if field.cursor > 0 {
                let cur = field.cursor;
                let new_cursor = prev_grapheme(&field.value, cur);
                field.value.drain(new_cursor..cur);
                field.cursor = new_cursor;
                mutated = true;
            }
            ev.propagate(false);
        }
        KeyCode::Delete => {
            let cur = field.cursor;
            if cur < field.value.len() {
                let next = next_grapheme(&field.value, cur);
                field.value.drain(cur..next);
                mutated = true;
            }
            ev.propagate(false);
        }
        KeyCode::Enter | KeyCode::NumpadEnter => {
            if field.submit_on_enter {
                commands.trigger(TextFieldSubmitted {
                    entity: ev.focused_entity,
                });
            }
            ev.propagate(false);
        }
        _ => {
            if let Key::Character(ref s) = input.logical_key {
                if s.chars().all(|c| !c.is_control()) {
                    let s = s.to_string();
                    let cur = field.cursor;
                    field.value.insert_str(cur, &s);
                    field.cursor = cur + s.len();
                    mutated = true;
                    ev.propagate(false);
                }
            } else if matches!(input.logical_key, Key::Space) {
                let cur = field.cursor;
                field.value.insert(cur, ' ');
                field.cursor = cur + 1;
                mutated = true;
                ev.propagate(false);
            }
        }
    }

    if mutated {
        let value = field.value.clone();
        commands.trigger(ValueChange {
            source: ev.focused_entity,
            value,
            is_final: false,
        });
    }
}

fn sync_display(
    time: Res<Time<Real>>,
    focus: Option<Res<InputFocus>>,
    q_fields: Query<&TextField>,
    mut q_display: Query<(&TextFieldDisplay, &mut Text, &mut TextColor)>,
) {
    let caret_on = time.elapsed_secs().rem_euclid(1.0) < 0.5;
    let focused = focus.and_then(|f| f.get());
    for (display, mut text, mut color) in q_display.iter_mut() {
        let Ok(field) = q_fields.get(display.owner) else {
            continue;
        };
        let is_focused = focused == Some(display.owner);
        let raw = if field.value.is_empty() && !is_focused {
            color.0 = Color::srgb(0.5, 0.5, 0.55);
            field.placeholder.clone()
        } else {
            color.0 = Color::srgb(0.92, 0.92, 0.95);
            if field.mask {
                "*".repeat(field.value.chars().count())
            } else {
                field.value.clone()
            }
        };

        if is_focused && caret_on {
            let byte_pos = display_cursor(field, &raw);
            let mut s = String::with_capacity(raw.len() + 1);
            s.push_str(&raw[..byte_pos]);
            s.push('|');
            s.push_str(&raw[byte_pos..]);
            text.0 = s;
        } else {
            text.0 = raw;
        }
    }
}

// Field cursors use UTF-8 byte offsets. Masked text uses one ASCII byte per scalar.
fn display_cursor(field: &TextField, raw: &str) -> usize {
    let mut cursor = field.cursor.min(field.value.len());
    while !field.value.is_char_boundary(cursor) {
        cursor -= 1;
    }
    if field.mask {
        field.value[..cursor].chars().count().min(raw.len())
    } else {
        cursor.min(raw.len())
    }
}

fn sync_focus_border(
    focus: Option<Res<InputFocus>>,
    mut q: Query<(Entity, &mut BorderColor, Has<TextEntryActive>), With<TextField>>,
) {
    let focused = focus.and_then(|f| f.get());
    for (e, mut bc, editing) in q.iter_mut() {
        *bc = BorderColor::all(border_color_for(Some(e) == focused, editing));
    }
}

fn prev_grapheme(s: &str, cursor: usize) -> usize {
    if cursor == 0 {
        return 0;
    }
    s[..cursor]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_grapheme(s: &str, cursor: usize) -> usize {
    if cursor >= s.len() {
        return s.len();
    }
    let c = s[cursor..].chars().next().unwrap();
    cursor + c.len_utf8()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn border_color_distinguishes_idle_focused_and_editing() {
        let idle = border_color_for(false, false);
        let focused = border_color_for(true, false);
        let editing = border_color_for(true, true);
        assert_ne!(idle, focused);
        assert_ne!(focused, editing);
        assert_ne!(idle, editing);
        assert_eq!(border_color_for(false, true), idle);
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;

    #[test]
    fn unicode_caret_uses_byte_offsets_and_mask_uses_scalar_count() {
        let mut field = TextField {
            value: "é界x".into(),
            cursor: 2,
            ..default()
        };
        assert_eq!(display_cursor(&field, &field.value), 2);
        assert_eq!(next_grapheme(&field.value, 2), 5);
        assert_eq!(prev_grapheme(&field.value, 5), 2);
        field.mask = true;
        assert_eq!(display_cursor(&field, "***"), 1);
        field.cursor = 5;
        assert_eq!(display_cursor(&field, "***"), 2);
    }

    #[test]
    fn focused_input_edits_unicode_and_emits_submit() {
        #[derive(Resource, Default)]
        struct Submits(usize);
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Submits>()
            .add_observer(text_field_on_key)
            .add_observer(|_: On<TextFieldSubmitted>, mut n: ResMut<Submits>| n.0 += 1);
        let window = app.world_mut().spawn_empty().id();
        let entity = app
            .world_mut()
            .spawn(TextField {
                submit_on_enter: true,
                ..default()
            })
            .id();
        for (key_code, logical_key) in [
            (KeyCode::KeyA, Key::Character("é界".into())),
            (KeyCode::ArrowLeft, Key::ArrowLeft),
            (KeyCode::Delete, Key::Delete),
            (KeyCode::Enter, Key::Enter),
        ] {
            app.world_mut().trigger(FocusedInput::new(
                entity,
                KeyboardInput {
                    key_code,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window,
                },
                window,
            ));
            app.world_mut().flush();
        }
        let field = app.world().get::<TextField>(entity).unwrap();
        assert_eq!(field.value, "é");
        assert_eq!(field.cursor, 2);
        assert_eq!(app.world().resource::<Submits>().0, 1);
    }
}
