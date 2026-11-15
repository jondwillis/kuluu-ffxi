use std::collections::{HashMap, HashSet};

use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;

use super::{write_state, KeyMsg};

#[derive(Debug, Clone)]
pub struct Chord {
    key: String,
    modifiers: Vec<(KeyCode, Key)>,
    state: Option<ButtonState>,
}

#[derive(Debug)]
pub enum Request {
    Chord(Chord),
    PadConnect,
    PadDisconnect,
    PadButton(GamepadButton, f32),
    PadAxis(GamepadAxis, f32),
    Reset,
    PeerReset,
}

pub fn parse(v: &serde_json::Value) -> Option<Request> {
    let obj = v.as_object()?;
    if obj.contains_key("reset") {
        return (obj.len() == 1 && v["reset"].as_bool()?).then_some(Request::Reset);
    }
    if let Some(pad) = obj.get("gamepad") {
        if obj.len() != 1 {
            return None;
        }
        let p = pad.as_object()?;
        if p.len() == 1 {
            return match p.get("connection")?.as_str()? {
                "connect" => Some(Request::PadConnect),
                "disconnect" => Some(Request::PadDisconnect),
                _ => None,
            };
        }
        if p.len() != 2 {
            return None;
        }
        let value = p.get("value")?.as_f64()? as f32;
        if !value.is_finite() {
            return None;
        }
        if let Some(name) = p.get("button") {
            let button = match name.as_str()? {
                "south" => GamepadButton::South,
                "east" => GamepadButton::East,
                "north" => GamepadButton::North,
                "west" => GamepadButton::West,
                "c" => GamepadButton::C,
                "z" => GamepadButton::Z,
                "left_trigger" => GamepadButton::LeftTrigger,
                "left_trigger2" => GamepadButton::LeftTrigger2,
                "right_trigger" => GamepadButton::RightTrigger,
                "right_trigger2" => GamepadButton::RightTrigger2,
                "select" => GamepadButton::Select,
                "start" => GamepadButton::Start,
                "mode" => GamepadButton::Mode,
                "left_thumb" => GamepadButton::LeftThumb,
                "right_thumb" => GamepadButton::RightThumb,
                "dpad_up" => GamepadButton::DPadUp,
                "dpad_down" => GamepadButton::DPadDown,
                "dpad_left" => GamepadButton::DPadLeft,
                "dpad_right" => GamepadButton::DPadRight,
                _ => return None,
            };
            return (0.0..=1.0)
                .contains(&value)
                .then_some(Request::PadButton(button, value));
        }
        let axis = match p.get("axis")?.as_str()? {
            "left_x" => GamepadAxis::LeftStickX,
            "left_y" => GamepadAxis::LeftStickY,
            "right_x" => GamepadAxis::RightStickX,
            "right_y" => GamepadAxis::RightStickY,
            "left_z" => GamepadAxis::LeftZ,
            "right_z" => GamepadAxis::RightZ,
            _ => return None,
        };
        if !(-1.0..=1.0).contains(&value) {
            return None;
        }
        // The wire uses SDL stick coordinates: positive Y points down. Bevy uses positive Y up.
        let value = if matches!(axis, GamepadAxis::LeftStickY | GamepadAxis::RightStickY) {
            -value
        } else {
            value
        };
        return Some(Request::PadAxis(axis, value));
    }
    let mods = obj.get("modifiers")?.as_array()?;
    if obj
        .keys()
        .any(|k| !matches!(k.as_str(), "key" | "modifiers" | "down" | "up"))
    {
        return None;
    }
    let key = obj.get("key")?.as_str()?.to_ascii_lowercase();
    KeyMsg::resolve(&key)?;
    let mut modifiers = Vec::new();
    for modifier in mods {
        let pair = match modifier.as_str()? {
            "ctrl" | "ctrl_left" => (KeyCode::ControlLeft, Key::Control),
            "ctrl_right" => (KeyCode::ControlRight, Key::Control),
            "alt" | "alt_left" => (KeyCode::AltLeft, Key::Alt),
            "alt_right" => (KeyCode::AltRight, Key::Alt),
            "shift" | "shift_left" => (KeyCode::ShiftLeft, Key::Shift),
            "shift_right" => (KeyCode::ShiftRight, Key::Shift),
            "super" | "super_left" => (KeyCode::SuperLeft, Key::Super),
            "super_right" => (KeyCode::SuperRight, Key::Super),
            _ => return None,
        };
        if modifiers.iter().any(|(code, _)| *code == pair.0) {
            return None;
        }
        modifiers.push(pair);
    }
    let state = match (obj.get("down"), obj.get("up")) {
        (None, None) => None,
        (Some(d), None) if d.as_bool()? => Some(ButtonState::Pressed),
        (None, Some(u)) if u.as_bool()? => Some(ButtonState::Released),
        _ => return None,
    };
    Some(Request::Chord(Chord {
        key,
        modifiers,
        state,
    }))
}

#[derive(Resource, Default)]
pub struct SyntheticInput {
    held: HashMap<KeyCode, (Key, Entity)>,
    peer_held: HashMap<KeyCode, (Key, Entity, usize)>,
    chords: HashMap<KeyCode, Vec<(KeyCode, Key)>>,
    pad: Option<Entity>,
    buttons: HashSet<GamepadButton>,
    axes: HashSet<GamepadAxis>,
    retired: Vec<Entity>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct Injection<'w, 's> {
    state: Option<ResMut<'w, SyntheticInput>>,
    connections: Option<ResMut<'w, Messages<GamepadConnectionEvent>>>,
    raw: Option<ResMut<'w, Messages<RawGamepadEvent>>>,
    commands: Commands<'w, 's>,
}

impl Injection<'_, '_> {
    pub fn key(
        &mut self,
        events: &mut MessageWriter<KeyboardInput>,
        window: Entity,
        code: KeyCode,
        key: Key,
        state: ButtonState,
    ) {
        self.track(window, code, key.clone(), state);
        write_state(events, window, code, key, state);
    }

    pub fn track(&mut self, window: Entity, code: KeyCode, key: Key, state: ButtonState) {
        if let Some(owned) = self.state.as_mut() {
            match state {
                ButtonState::Pressed => {
                    owned.held.insert(code, (key, window));
                }
                ButtonState::Released => {
                    owned.held.remove(&code);
                }
            }
        }
    }

    fn peer_key(
        &mut self,
        events: &mut MessageWriter<KeyboardInput>,
        window: Entity,
        code: KeyCode,
        key: Key,
        pressed: ButtonState,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        match pressed {
            ButtonState::Pressed => {
                if let Some((_, _, count)) = state.peer_held.get_mut(&code) {
                    *count += 1;
                    return;
                }
                state.peer_held.insert(code, (key.clone(), window, 1));
            }
            ButtonState::Released => {
                let Some((_, _, count)) = state.peer_held.get_mut(&code) else {
                    return;
                };
                *count -= 1;
                if *count != 0 {
                    return;
                }
                state.peer_held.remove(&code);
            }
        }
        write_state(events, window, code, key, pressed);
    }

    pub fn apply(
        &mut self,
        request: Request,
        events: &mut MessageWriter<KeyboardInput>,
        window: Entity,
        deferred: &mut Vec<KeyMsg>,
    ) {
        match request {
            Request::Chord(chord) => {
                let pressed = chord.state.unwrap_or(ButtonState::Pressed);
                let (code, key) = KeyMsg::resolve(&chord.key).expect("validated chord");
                let Some(state) = self.state.as_mut() else {
                    return;
                };
                if pressed == ButtonState::Pressed {
                    if state.chords.contains_key(&code) {
                        return;
                    }
                    state.chords.insert(code, chord.modifiers.clone());
                    for (modifier, key) in &chord.modifiers {
                        self.peer_key(events, window, *modifier, key.clone(), pressed);
                    }
                    self.peer_key(events, window, code, key, pressed);
                    if chord.state.is_none() {
                        deferred.push(KeyMsg::Injection(Request::Chord(Chord {
                            state: Some(ButtonState::Released),
                            ..chord
                        })));
                    }
                } else {
                    let Some(modifiers) = state.chords.remove(&code) else {
                        return;
                    };
                    self.peer_key(events, window, code, key, pressed);
                    for (modifier, key) in modifiers.iter().rev() {
                        self.peer_key(events, window, *modifier, key.clone(), pressed);
                    }
                }
            }
            Request::PadConnect => {
                let (Some(state), Some(connections)) =
                    (self.state.as_mut(), self.connections.as_mut())
                else {
                    return;
                };
                if state.pad.is_none() {
                    let entity = self.commands.spawn_empty().id();
                    state.pad = Some(entity);
                    connections.write(GamepadConnectionEvent::new(
                        entity,
                        GamepadConnection::Connected {
                            name: "Kuluu synthetic gamepad".into(),
                            vendor_id: None,
                            product_id: None,
                        },
                    ));
                }
            }
            Request::PadDisconnect => self.disconnect(),
            Request::PadButton(button, value) => {
                let (Some(state), Some(raw)) = (self.state.as_mut(), self.raw.as_mut()) else {
                    return;
                };
                if let Some(pad) = state.pad {
                    if value == 0.0 {
                        state.buttons.remove(&button);
                    } else {
                        state.buttons.insert(button);
                    }
                    raw.write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                        pad, button, value,
                    )));
                }
            }
            Request::PadAxis(axis, value) => {
                let (Some(state), Some(raw)) = (self.state.as_mut(), self.raw.as_mut()) else {
                    return;
                };
                if let Some(pad) = state.pad {
                    if value == 0.0 {
                        state.axes.remove(&axis);
                    } else {
                        state.axes.insert(axis);
                    }
                    raw.write(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                        pad, axis, value,
                    )));
                }
            }
            Request::Reset => self.reset(events),
            Request::PeerReset => self.reset_peer(events),
        }
    }

    pub fn reset_on_exit(
        &mut self,
        events: &mut MessageWriter<KeyboardInput>,
        keys: Option<&mut ButtonInput<KeyCode>>,
    ) {
        if let (Some(state), Some(keys)) = (self.state.as_ref(), keys) {
            for code in state.held.keys().chain(state.peer_held.keys()) {
                keys.release(*code);
            }
        }
        self.reset(events);
        if let Some(state) = self.state.as_mut() {
            for entity in state.retired.drain(..) {
                self.commands.entity(entity).despawn();
            }
        }
    }

    fn disconnect(&mut self) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let Some(pad) = state.pad.take() else {
            return;
        };
        if let Some(raw) = self.raw.as_mut() {
            for button in state.buttons.drain() {
                raw.write(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                    pad, button, 0.0,
                )));
            }
            for axis in state.axes.drain() {
                raw.write(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                    pad, axis, 0.0,
                )));
            }
        }
        if let Some(connections) = self.connections.as_mut() {
            connections.write(GamepadConnectionEvent::new(
                pad,
                GamepadConnection::Disconnected,
            ));
        }
        state.retired.push(pad);
    }

    pub fn reset_peer(&mut self, events: &mut MessageWriter<KeyboardInput>) {
        if let Some(state) = self.state.as_mut() {
            for (code, (key, window, _)) in state.peer_held.drain() {
                write_state(events, window, code, key, ButtonState::Released);
            }
        }
        if let Some(state) = self.state.as_mut() {
            state.chords.clear();
        }
        self.disconnect();
    }

    pub fn reset(&mut self, events: &mut MessageWriter<KeyboardInput>) {
        if let Some(state) = self.state.as_mut() {
            for (code, (key, window)) in state.held.drain() {
                write_state(events, window, code, key, ButtonState::Released);
            }
        }
        self.reset_peer(events);
    }
}

pub fn retire(mut commands: Commands, mut state: ResMut<SyntheticInput>) {
    for entity in state.retired.drain(..) {
        commands.entity(entity).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyDrivePlugin, KeyDriveQueue};
    use bevy::input::gamepad::Gamepad;
    use bevy::window::PrimaryWindow;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            KeyDrivePlugin::default(),
        ));
        app.world_mut().spawn(PrimaryWindow);
        app
    }

    fn send(app: &mut App, line: &str) {
        let msg = KeyMsg::from_json_line(line).expect("valid request");
        app.world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .push(msg);
    }

    #[test]
    fn chord_spans_input_frames_and_reset_releases_holds() {
        let mut app = app();
        send(&mut app, r#"{"key":"a","modifiers":["ctrl","alt"]}"#);
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(keys.pressed(KeyCode::ControlLeft));
        assert!(keys.pressed(KeyCode::AltLeft));
        assert!(keys.just_pressed(KeyCode::KeyA));
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::ControlLeft));
        assert!(!keys.pressed(KeyCode::AltLeft));
        assert!(!keys.pressed(KeyCode::KeyA));
        send(&mut app, r#"{"key":"c","modifiers":["ctrl"],"down":true}"#);
        app.update();
        send(&mut app, r#"{"reset":true}"#);
        app.update();
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyC));
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::ControlLeft));
    }

    #[test]
    fn shared_modifier_remains_held_until_its_last_chord_releases() {
        let mut app = app();
        send(&mut app, r#"{"key":"a","modifiers":["ctrl"],"down":true}"#);
        send(&mut app, r#"{"key":"c","modifiers":["ctrl"],"down":true}"#);
        app.update();
        app.update();
        send(&mut app, r#"{"key":"a","modifiers":["ctrl"],"up":true}"#);
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::KeyA));
        assert!(keys.pressed(KeyCode::KeyC));
        assert!(keys.pressed(KeyCode::ControlLeft));
        app.world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .push(KeyMsg::Injection(Request::PeerReset));
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        assert!(!keys.pressed(KeyCode::ControlLeft));
        assert!(!keys.pressed(KeyCode::KeyC));
    }

    #[test]
    fn pad_uses_bevy_input_and_disconnect_preserves_other_entities() {
        let mut app = app();
        let unrelated = app.world_mut().spawn_empty().id();
        send(&mut app, r#"{"gamepad":{"connection":"connect"}}"#);
        app.update();
        let pad = app.world().resource::<SyntheticInput>().pad.unwrap();
        assert!(app.world().get::<Gamepad>(pad).is_some());
        send(&mut app, r#"{"gamepad":{"button":"south","value":1}}"#);
        send(&mut app, r#"{"gamepad":{"axis":"left_y","value":1}}"#);
        app.update();
        let gamepad = app.world().get::<Gamepad>(pad).unwrap();
        assert!(gamepad.pressed(GamepadButton::South));
        assert_eq!(gamepad.get(GamepadAxis::LeftStickY), Some(-1.0));
        send(&mut app, r#"{"gamepad":{"connection":"disconnect"}}"#);
        app.update();
        assert!(app.world().get_entity(pad).is_err());
        assert!(app.world().get_entity(unrelated).is_ok());
        send(&mut app, r#"{"gamepad":{"connection":"connect"}}"#);
        app.update();
        assert_ne!(app.world().resource::<SyntheticInput>().pad, Some(pad));
    }

    #[test]
    fn rejects_invalid_requests() {
        for line in [
            r#"{"key":"a","modifiers":["ctrl","ctrl_left"]}"#,
            r#"{"key":"unknown","modifiers":["ctrl"]}"#,
            r#"{"key":"a","modifiers":["banana"]}"#,
            r#"{"gamepad":{"axis":"left_x","value":1.1}}"#,
            r#"{"gamepad":{"button":"south","value":-0.1}}"#,
            r#"{"gamepad":{"button":"south","value":1,"extra":true}}"#,
            r#"{"reset":false}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
    }

    #[test]
    fn peer_cleanup_leaves_legacy_holds_until_explicit_up() {
        let mut app = app();
        send(&mut app, r#"{"key":"w","down":true}"#);
        app.world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .push(KeyMsg::Injection(Request::PeerReset));
        app.update();
        assert!(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW));
        send(&mut app, r#"{"key":"w","up":true}"#);
        app.world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .push(KeyMsg::Injection(Request::PeerReset));
        app.update();
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW));
    }
}
