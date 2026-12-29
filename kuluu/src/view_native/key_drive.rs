//! Generic synthetic-key injection listener (`FFXI_KEY_DRIVE`) — same pattern as
//! `FFXI_STAIR_DRIVE` in [crate::view_native::input]. A TCP JSON-line driver
//! queues input and typed host-control requests; `key_drive_system` (First) routes them.
//! Synthetic keys enter Bevy's
//! global `KeyboardInput` event stream so the launcher UI screens (login, char
//! select, ...) react to remote input with NO OS keystrokes and no window
//! focus required. The same mechanism works in-game: systems that read raw
//! keyboard events see the synthetic presses exactly like real key hits.
//!
//! Protocol — one JSON object per line, and one reply line for each: a query's reading, or
//! `{"ack":true}`, or `{"ack":false,"error":"..."}` (see `listener`):
//!   {"key":"Enter"}          tap (press + release) a named or single-char key
//!   {"key":"W","down":true}  press and HOLD (pair with up)
//!   {"key":"W","up":true}    release a held key
//!   {"text":"abc123"}       type literal text; one character tap per frame
//!   {"screenshot":"frame.png"} request an asynchronous capture of this app
//!   {"capture_burst":{"dir":"/abs/dir","fps":30,"count":300}} harness burst: per-frame readbacks
//!     (fps at most 240, count 1..=3600), PNGs encoded off the render thread, `dir/timestamps.json`
//!   {"echo":"text"}         print one local echo line in the chat log, as `/echo text` does
//!   {"close":true}           request normal primary-window closure
//!   {"resize":[960,600]}     request integral logical dimensions, each 1..4096
//!   {"query":"knobs"}        ask what this build can drive: one JSON reply on the connection
//!   {"query":"chat_sources"} read published Chat sources; queued read waits at most two seconds
//!   {"query":"world_input"} read local target/mode and published pose through the same queue;
//!     `camera` adds the chase rig and operator view rotation (null outside the game)
//!   {"target":{"id":17719297}} make one actor the target, or {"target":{"index":7}} by zone index;
//!     the reply is `{"query":"target","status":"ok","id":N,"act_index":N}` or a refusal
//!   {"camera":{"pitch":0.2,"yaw":1.5,"distance":4.5}} set the chase rig angles (radians) and standoff
//!     (yalms); any field alone, pitch and distance clamp to range, `world_input` camera reads back.
//!     `"focal":242` sets the third-person view zoom, clamped to 242..900 (`view_focal` reads back)
//!   {"camera_pose":{"yaw":1.5,"pitch":0.9,"distance":25}} place the camera on an orbit of the player's
//!     anchor past the rig's pitch and distance limits (radial yalms, pitch short of vertical); omitted
//!     fields keep their value. {"camera_pose":{"clear":true}} returns control. `world_input` camera
//!     `pose_override` reads it back, null when clear
//!   {"cursor":[640,360]}     move the pointer in logical window pixels
//!   {"motion":[12,-6]}        send a raw device delta independently of absolute cursor position
//!   {"button":"left","down":true} press a mouse button; use `up` to release
//!   {"key":"a","modifiers":["ctrl"]} tap a chord; `down` and `up` hold or release
//!   {"gamepad":{"connection":"connect"}} connect the synthetic pad
//!   {"gamepad":{"button":"south","value":1}} set a button in 0..1
//!   {"gamepad":{"axis":"left_y","value":1}} set an SDL-oriented axis in -1..1
//!   {"gamepad":{"connection":"disconnect"}} disconnect the synthetic pad
//!   {"reset":true}          release synthetic keys and disconnect the pad
//!   {"wheel":[0,-1]}         scroll [dx, dy] lines at the current pointer, each within +-20
//!   {"query":"zone_lod","placement":"_ron_w10_m"} read drawn LOD per zone placement; `placement` optional
//!   {"query":"particle_census","id":"wata","elements":true} read live particle generators; `id` (generator
//!     or directory) and `elements` (per-element age and position, newest first) optional; live
//!     0x22 haze fields add one `distortion` row per generator
//!   {"query":"distortion_draws"} read the last screen-space haze draw: per-field displacement in pixels
//!   {"query":"effect_draws"} list live effect elements: id, class (screen-copy or particle), screen rect, age
//!   {"query":"sun_screen"} read the sun's screen position (physical pixels), direction and altitude from state
//!   {"query":"moon_screen"} read the moon's screen position, direction, elevation, focal length and which moon
//!     is drawn
//!   {"query":"event_actors"} list the event 0xAE per-actor fields of every entity
//!   {"query":"model_draws"} list actors with meshes, how many are in the main view's visible list, and the
//!     Character Models Displayed and Clipping Plane settings, each nameplate's visibility and each dead mob's
//!     despawn phase
//!   {"query":"actor_joints","id":"<entity id>"} one actor's posed joint world matrices in guest coordinates
//!   {"query":"transport_pose"} list transport entities (kind 0x3E): id, index, name, rendered pose pos and yaw, host_s
//!   {"query":"fog_range"} read the fog start and end applied per draw class (landscape per zone and area, entity), with the terrain lights
//!   {"query":"point_lights"} read the zone point lights in the scene: id, directory, colour, theta, range,
//!     position in guest axes, and element age in routine frames
//!   {"query":"screen_colour"} read the event screen fade and added colour (base, flash, overlay display),
//!     cutscene_active, and the last scheduler cues, applied 0x72 stages and clears, with host seconds
//!   {"query":"menu_stack"} read the open menu levels: title, cursor row, row label and list length
//!   {"query":"unity_info"} read the Unity Information page: rows with values, setting orb and cursor
//!   {"query":"entities"} read the snapshot entity table: id, name, model, pos, animation byte and status
//!   {"query":"chat_log","since":N,"limit":N} read chat lines as seq, retail log mode and text
//!   {"query":"config"} read the current value of every Config option by name
//!   {"query":"recasts"} read spell and ability recast timers (id, remaining seconds) from the published scene
//!   {"query":"routine_clock"} read the routine frames and host seconds of every update so far
//!   {"query":"body_overlay"} read each actor's routine overlay colour, texture offset and frames left
//!   {"query":"routine_census","id":"d1s1"} read routine start and end times; `id` (routine name) is optional
//!   {"menu_cursor_reset":true} put the top menu level's cursor on row 0
//!
//! `world_input` preserves raw scene fields. Its `session` object identifies app phase and published session stage.
//! Session poses require an identified in-zone publication; readbacks do not establish transport liveness or rendered visibility.
//!
//! Wait for the capture output before requesting closure. These are native host controls, not game commands.

mod actor_joints;
mod body_overlay;
mod camera_pose;
mod camera_set;
mod chat_log;
mod clock_hold;
#[cfg(test)]
mod compact_keys;
mod config;
mod distortion_draws;
mod effect_draws;
mod entities;
mod event_actors;
mod event_state;
mod failed_query;
mod fog_range;
mod input_injection;
mod key_names;
mod knob_query;
#[cfg(test)]
mod knob_query_tests;
#[cfg(test)]
mod layout_keys;
mod listener;
mod menu_stack;
mod model_draws;
mod moon_screen;
mod particle_census;
mod point_lights;
mod recasts;
mod resize;
#[cfg(test)]
mod rest_keys;
mod routine_census;
mod routine_clock;
mod rumble;
mod scene_reads;
mod screen_colour;
mod select_target;
mod state_query;
mod sun_screen;
#[cfg(test)]
mod target_keys;
mod transport_pose;
mod unity_info;
mod world_input;
mod zone_lod;

use super::target_selection::by_id::SelectByIdQueue;
pub use camera_pose::CameraPoseOverride;
use camera_pose::CameraPoseRequest;
use camera_set::CameraSet;
use effect_draws::Read as Draw;
use input_injection::{Injection, Request, SyntheticInput};
use key_names::{char_keycode, digit_keycode, punctuation_key};
use knob_query::knob_query_reply;
use kuluu_session::debug_control::TargetSelector;
pub use listener::serve_key_drive;
pub use state_query::StateQuery;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use world_input::world_input_response;
#[cfg(test)]
use world_input::{camera_json, lock_on_json, CameraReading};

use bevy::input::keyboard::{Key, KeyCode, KeyboardInput, NativeKeyCode};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// Optional native host controls. A default instance injects queued requests without listening.
/// Listening requires the launcher's runtime; missing runtime support disables only the listener.
/// Registers `KeyboardInput` messages. Input consumers remain owned by their existing plugins.
#[derive(Default)]
pub struct KeyDrivePlugin {
    listen_addr: Option<SocketAddr>,
}

impl KeyDrivePlugin {
    pub fn listening_on(addr: SocketAddr) -> Self {
        Self {
            listen_addr: Some(addr),
        }
    }

    pub fn from_environment() -> Self {
        Self {
            listen_addr: std::env::var("FFXI_KEY_DRIVE").ok().map(|spec| {
                spec.parse().unwrap_or_else(|_| {
                    let port = spec.trim_start_matches(':').parse().unwrap_or(9538);
                    SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port))
                })
            }),
        }
    }
}

/// Host injection precedes the `PreUpdate` input and picking consumers.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyDriveInjection;

#[derive(Resource)]
struct KeyDriveListener {
    addr: Option<SocketAddr>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl KeyDriveListener {
    fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            // Accepted sockets are handled inside this task, so cancellation closes them too.
            task.abort();
        }
    }
}

impl Drop for KeyDriveListener {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Plugin for KeyDrivePlugin {
    fn build(&self, app: &mut App) {
        if self.listen_addr.is_some() {
            app.add_message::<bevy::input::gamepad::GamepadRumbleRequest>()
                .init_resource::<rumble::Trace>()
                .add_systems(PostUpdate, rumble::collect);
        }
        app.add_message::<KeyboardInput>()
            .init_resource::<KeyDriveQueue>()
            .init_resource::<SyntheticInput>()
            .init_resource::<CameraPoseOverride>()
            .add_systems(
                Update,
                camera_pose::apply_camera_pose
                    .after(super::camera_collision::resolve_camera)
                    .before(kuluu_render::nameplate_billboard::update_nameplate_billboards_system)
                    .run_if(resource_exists::<kuluu_render::CameraMode>)
                    .run_if(resource_exists::<kuluu_render::cutscene::CutsceneMode>),
            )
            .insert_resource(KeyDriveListener {
                addr: self.listen_addr,
                task: None,
            })
            .add_systems(Startup, start_listener)
            .add_systems(First, key_drive_system.in_set(KeyDriveInjection))
            .add_systems(PostUpdate, input_injection::retire)
            .add_systems(
                Last,
                stop_listener_on_exit.in_set(bevy::app::OnAppExitSystems),
            );
    }
}

fn start_listener(
    mut listener: ResMut<KeyDriveListener>,
    queue: Res<KeyDriveQueue>,
    runtime: Option<Res<super::launcher_ui::RuntimeHandle>>,
) {
    let Some(addr) = listener.addr else { return };
    let Some(runtime) = runtime else {
        tracing::warn!(%addr, "FFXI_KEY_DRIVE requires a runtime; listener disabled");
        return;
    };
    let queue = queue.0.clone();
    listener.task = Some(runtime.0.spawn(serve_key_drive(addr, queue, None)));
}

fn stop_listener_on_exit(
    exit: Option<Res<Messages<AppExit>>>,
    mut listener: ResMut<KeyDriveListener>,
    queue: Res<KeyDriveQueue>,
    mut injection: Injection,
    mut events: MessageWriter<KeyboardInput>,
    mut keys: Option<ResMut<ButtonInput<KeyCode>>>,
) {
    if exit.is_some_and(|messages| !messages.is_empty()) {
        listener.stop();
        injection.reset_on_exit(&mut events, keys.as_deref_mut());
        if let Ok(mut messages) = queue.0.lock() {
            messages.clear();
        }
    }
}

/// Largest scroll, in lines on either axis, that one wheel request may carry.
const MAX_WHEEL_LINES: f32 = 20.0;

/// One queued input or host-control request.
#[derive(Debug)]
pub enum KeyMsg {
    Injection(Request),
    Tap(String),
    Press(String),
    Release(String),
    Type(String),
    Cursor(Vec2),
    Motion(Vec2),
    MouseButton(MouseButton, ButtonState),
    /// Scroll in lines, `y` positive away from the user.
    Wheel(Vec2),
    Screenshot(PathBuf),
    /// Harness burst: per-frame readbacks encoded off the render thread.
    CaptureBurst(super::screenshot::capture_burst::BurstRequest),
    /// Set the chase rig angles in radians; a missing field stays unchanged.
    Camera(CameraSet),
    /// Place the camera past the rig's limits until cleared.
    CameraPose(CameraPoseRequest),
    /// Put the top menu level's cursor on row 0. No reply; read it back with `menu_stack`.
    MenuCursorReset,
    Close,
    /// Print one local Echo line without typing, for repeatable log trials.
    Echo(String),
    Resize(UVec2),
    Query(StateQuery),
    /// Make one actor the target. The listener attaches the reply capability.
    SelectTarget(
        TargetSelector,
        Option<tokio::sync::oneshot::Sender<serde_json::Value>>,
    ),
    ReadRumble(bool, tokio::sync::oneshot::Sender<serde_json::Value>),
    /// Internal reply capability attached by the listener, never decoded from a driver line.
    ReadChatSources(tokio::sync::oneshot::Sender<serde_json::Value>),
    /// Internal reply capability for a read of local input state and published scene data.
    ReadWorldInput(tokio::sync::oneshot::Sender<serde_json::Value>),
    /// Internal reply capability for the zone placement LOD readout, optionally for one placement.
    ReadZoneLod(
        Option<[u8; 16]>,
        tokio::sync::oneshot::Sender<serde_json::Value>,
    ),
    /// Internal reply capability for the particle census: generator filter and per-element listing.
    ReadParticleCensus(
        Option<[u8; 4]>,
        bool,
        tokio::sync::oneshot::Sender<serde_json::Value>,
    ),
    /// Internal reply capability for the open menu levels and their cursors, or with `true` the
    /// Unity Information page.
    ReadMenuStack(bool, tokio::sync::oneshot::Sender<serde_json::Value>),
    /// Internal reply capability for the recast timers, entity list, chat lines or Config values.
    ReadScene(
        scene_reads::Read,
        tokio::sync::oneshot::Sender<serde_json::Value>,
    ),
    /// Internal reply capability for the last screen-space haze draw.
    /// The haze draw log, the flat effect element list, the sun's projected screen position, or
    /// the actors the main view submits meshes for.
    ReadDistortionDraws(
        effect_draws::Read,
        tokio::sync::oneshot::Sender<serde_json::Value>,
    ),
    /// Internal only (never produced by [KeyMsg::from_json_line]): the
    /// deferred release half of a typed character, re-queued one frame after
    /// its press so `just_pressed` consumers see the edge.
    TypedRelease(char),
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StateQueryLine {
    query: String,
    #[serde(default)]
    clear: bool,
    #[serde(default)]
    placement: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    elements: Option<bool>,
    #[serde(default)]
    since: Option<u64>,
    #[serde(default)]
    limit: Option<usize>,
}

impl KeyMsg {
    /// Decode one driver line into a message (see module docs for the
    /// protocol). A lone key name is a tap; explicit down/up give hold
    /// control.
    pub fn from_json_line(line: &str) -> Option<Self> {
        let v = serde_json::from_str::<serde_json::Value>(line.trim()).ok()?;
        if let Some(motion) = v.get("motion") {
            let [x, y] = serde_json::from_value::<[f32; 2]>(motion.clone()).ok()?;
            let delta = Vec2::new(x, y);
            return (v.as_object()?.len() == 1 && delta.is_finite()).then_some(Self::Motion(delta));
        }
        if v.get("modifiers").is_some() || v.get("gamepad").is_some() || v.get("reset").is_some() {
            return input_injection::parse(&v).map(Self::Injection);
        }
        if v.get("target").is_some() {
            return select_target::parse(&v);
        }
        if v.get("query").is_some() {
            let query: StateQueryLine = serde_json::from_str(line).ok()?;
            return match query.query.as_str() {
                "rumble" => Some(Self::Query(StateQuery::Rumble(query.clear))),
                _ if v.get("clear").is_some() => None,
                _ if (query.since.is_some() || query.limit.is_some())
                    && query.query != "chat_log" =>
                {
                    None
                }
                _ if query.placement.is_some() && query.query != "zone_lod" => None,
                _ if query.elements.is_some() && query.query != "particle_census" => None,
                _ if query.id.is_some()
                    && !matches!(
                        query.query.as_str(),
                        "particle_census" | "actor_joints" | "routine_census"
                    ) =>
                {
                    None
                }
                "particle_census" => {
                    particle_census::parse_query(query.id, query.elements.unwrap_or(false))
                }
                "actor_joints" => actor_joints::parse_query(query.id),
                "routine_census" => routine_census::parse_query(query.id),
                "menu_stack" => Some(Self::Query(StateQuery::MenuStack)),
                "unity_info" => Some(Self::Query(StateQuery::UnityInfo)),
                "recasts" => Some(Self::Query(StateQuery::Recasts)),
                "entities" => Some(Self::Query(StateQuery::Entities)),
                "event_state" => Some(Self::Query(StateQuery::EventState)),
                "config" => Some(Self::Query(StateQuery::Config)),
                "chat_log" => Some(Self::Query(StateQuery::ChatLog {
                    since: query.since.unwrap_or(0),
                    limit: query.limit.unwrap_or(chat_log::DEFAULT_LIMIT),
                })),
                "distortion_draws" => Some(Self::Query(StateQuery::DistortionDraws)),
                "effect_draws" => Some(Self::Query(StateQuery::EffectDraws)),
                "sun_screen" => Some(Self::Query(StateQuery::SunScreen)),
                "moon_screen" => Some(Self::Query(StateQuery::MoonScreen)),
                "clock_hold" => Some(Self::Query(StateQuery::ClockHold)),
                "event_actors" => Some(Self::Query(StateQuery::EventActors)),
                "routine_clock" => Some(Self::Query(StateQuery::RoutineClock)),
                "body_overlay" => Some(Self::Query(StateQuery::BodyOverlay)),
                "model_draws" => Some(Self::Query(StateQuery::ModelDraws)),
                "transport_pose" => Some(Self::Query(StateQuery::TransportPose)),
                "point_lights" => Some(Self::Query(StateQuery::PointLights)),
                "fog_range" => Some(Self::Query(StateQuery::FogRange)),
                "screen_colour" => Some(Self::Query(StateQuery::ScreenColour)),
                "chat_sources" => Some(Self::Query(StateQuery::ChatSources)),
                "world_input" => Some(Self::Query(StateQuery::WorldInput)),
                "zone_lod" => zone_lod::parse_query(query.placement),
                _ => None,
            };
        }
        if let Some(reset) = v.get("menu_cursor_reset") {
            return (v.as_object()?.len() == 1 && reset.as_bool()?)
                .then_some(Self::MenuCursorReset);
        }
        if v.get("camera_pose").is_some() {
            return CameraPoseRequest::parse(line).map(Self::CameraPose);
        }
        if v.get("camera").is_some() {
            return CameraSet::parse(line).map(Self::Camera);
        }
        if v.get("resize").is_some() {
            return resize::parse(&v).map(Self::Resize);
        }
        if let Some(burst) = v.get("capture_burst") {
            if v.as_object()?.len() != 1 {
                return None;
            }
            return super::screenshot::capture_burst::BurstRequest::parse(burst)
                .map(Self::CaptureBurst);
        }
        if let Some(path) = v.get("screenshot") {
            let path = path.as_str()?;
            if path.is_empty() || path.contains('\0') {
                return None;
            }
            return Some(Self::Screenshot(PathBuf::from(path)));
        }
        if let Some(text) = v.get("echo") {
            let text = text.as_str()?;
            return (v.as_object()?.len() == 1 && !text.is_empty())
                .then(|| Self::Echo(text.to_string()));
        }
        if let Some(close) = v.get("close") {
            return close.as_bool()?.then_some(Self::Close);
        }
        if let Some(cursor) = v.get("cursor") {
            let [x, y] = serde_json::from_value::<[f32; 2]>(cursor.clone()).ok()?;
            return (x.is_finite() && y.is_finite()).then_some(Self::Cursor(Vec2::new(x, y)));
        }
        if let Some(wheel) = v.get("wheel") {
            let [x, y] = serde_json::from_value::<[f32; 2]>(wheel.clone()).ok()?;
            let bounded = |d: f32| d.is_finite() && d.abs() <= MAX_WHEEL_LINES;
            return (bounded(x) && bounded(y)).then_some(Self::Wheel(Vec2::new(x, y)));
        }
        if let Some(button) = v.get("button") {
            let button = match button.as_str()? {
                "left" => MouseButton::Left,
                "right" => MouseButton::Right,
                "middle" => MouseButton::Middle,
                _ => return None,
            };
            let state = match (v.get("down"), v.get("up")) {
                (Some(down), None) if down.as_bool()? => ButtonState::Pressed,
                (None, Some(up)) if up.as_bool()? => ButtonState::Released,
                _ => return None,
            };
            return Some(Self::MouseButton(button, state));
        }
        if let Some(text) = v.get("text").and_then(|x| x.as_str()) {
            return Some(KeyMsg::Type(text.to_string()));
        }
        let key = v.get("key")?.as_str()?;
        let down = v.get("down").and_then(|x| x.as_bool()).unwrap_or(false);
        let up = v.get("up").and_then(|x| x.as_bool()).unwrap_or(false);
        match (down, up) {
            (_, true) => Some(KeyMsg::Release(key.to_ascii_lowercase())),
            (true, false) => Some(KeyMsg::Press(key.to_ascii_lowercase())),
            _ => Some(KeyMsg::Tap(key.to_ascii_lowercase())),
        }
    }

    /// Resolve a key name to its physical + logical pair. Letters and digits map
    /// to `Key*`/`Digit*`; everything else is a named special key. Unknown
    /// names are rejected (logged by the system) rather than mis-mapped.
    pub fn resolve(name: &str) -> Option<(KeyCode, Key)> {
        let n = name.to_ascii_lowercase();
        if n.len() == 1 {
            let c = n.chars().next()?;
            let char_lk = || Key::Character(n.chars().collect());
            return match c {
                'a'..='z' => Some((char_keycode(c)?, char_lk())),
                '0'..='9' => Some((digit_keycode(c)?, char_lk())),
                '/' => Some((KeyCode::Slash, char_lk())),
                ',' => Some((KeyCode::Comma, char_lk())),
                '.' => Some((KeyCode::Period, char_lk())),
                '-' => Some((KeyCode::Minus, char_lk())),
                '[' => Some((KeyCode::BracketLeft, char_lk())),
                ']' => Some((KeyCode::BracketRight, char_lk())),
                _ => punctuation_key(&n),
            };
        }
        let (kc, lk) = match n.as_str() {
            "enter" | "return" => (KeyCode::Enter, Key::Enter),
            "numpadenter" => (KeyCode::NumpadEnter, Key::Enter),
            "escape" | "esc" => (KeyCode::Escape, Key::Escape),
            "tab" => (KeyCode::Tab, Key::Tab),
            "space" => (KeyCode::Space, Key::Space),
            "backspace" => (KeyCode::Backspace, Key::Backspace),
            "delete" | "del" => (KeyCode::Delete, Key::Delete),
            "home" => (KeyCode::Home, Key::Home),
            "end" => (KeyCode::End, Key::End),
            "pageup" | "pgup" => (KeyCode::PageUp, Key::PageUp),
            "pagedown" | "pgdn" => (KeyCode::PageDown, Key::PageDown),
            "up" => (KeyCode::ArrowUp, Key::ArrowUp),
            "down" => (KeyCode::ArrowDown, Key::ArrowDown),
            "left" => (KeyCode::ArrowLeft, Key::ArrowLeft),
            "right" => (KeyCode::ArrowRight, Key::ArrowRight),
            "numpad0" => (KeyCode::Numpad0, Key::Character("0".into())),
            "numpad1" => (KeyCode::Numpad1, Key::Character("1".into())),
            "numpad2" => (KeyCode::Numpad2, Key::Character("2".into())),
            "numpad3" => (KeyCode::Numpad3, Key::Character("3".into())),
            "numpad4" => (KeyCode::Numpad4, Key::Character("4".into())),
            "numpad5" => (KeyCode::Numpad5, Key::Character("5".into())),
            "numpad6" => (KeyCode::Numpad6, Key::Character("6".into())),
            "numpad7" => (KeyCode::Numpad7, Key::Character("7".into())),
            "numpad8" => (KeyCode::Numpad8, Key::Character("8".into())),
            "numpad9" => (KeyCode::Numpad9, Key::Character("9".into())),
            "numpadsubtract" => (KeyCode::NumpadSubtract, Key::Character("-".into())),
            "numpadadd" => (KeyCode::NumpadAdd, Key::Character("+".into())),
            "numpadmultiply" => (KeyCode::NumpadMultiply, Key::Character("*".into())),
            // The spellings `scripts/pair_drive.py` takes.
            "numpad-" => (KeyCode::NumpadSubtract, Key::Character("-".into())),
            "numpad+" => (KeyCode::NumpadAdd, Key::Character("+".into())),
            "numpad*" => (KeyCode::NumpadMultiply, Key::Character("*".into())),
            "minus" => (KeyCode::Minus, Key::Character("-".into())),
            "equal" => (KeyCode::Equal, Key::Character("=".into())),
            // F-keys, PrintScreen and ScrollLock: the headless drive's reach into
            // keybind-only actions (screenshot = Action::Screenshot on PrintScreen,
            // Hide Windows = Action::ToggleHud on ScrollLock in the Standard preset).
            "f1" => (KeyCode::F1, Key::F1),
            "f2" => (KeyCode::F2, Key::F2),
            "f3" => (KeyCode::F3, Key::F3),
            "f4" => (KeyCode::F4, Key::F4),
            "f5" => (KeyCode::F5, Key::F5),
            "f6" => (KeyCode::F6, Key::F6),
            "f7" => (KeyCode::F7, Key::F7),
            "f8" => (KeyCode::F8, Key::F8),
            "f9" => (KeyCode::F9, Key::F9),
            "f10" => (KeyCode::F10, Key::F10),
            "f11" => (KeyCode::F11, Key::F11),
            "f12" => (KeyCode::F12, Key::F12),
            "printscreen" | "prtsc" | "prtscn" => (KeyCode::PrintScreen, Key::PrintScreen),
            "scrolllock" | "scroll_lock" => (KeyCode::ScrollLock, Key::ScrollLock),
            _ => return punctuation_key(&n),
        };
        Some((kc, lk))
    }
}

/// Shared queue written by the listener task, drained by `key_drive_system`.
#[derive(Resource)]
pub struct KeyDriveQueue(pub Arc<Mutex<Vec<KeyMsg>>>);

impl Default for KeyDriveQueue {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }
}

/// The listener's own question: what can this build drive. Answering it here (rather than going
/// silent on an unknown line) is what lets a driver enumerate cases and env knobs instead of
/// transcribing them from a document that may be stale.
pub const KNOB_QUERY: &str = "knobs";

fn chat_sources_response(scene: Option<&kuluu_render::SceneState>) -> serde_json::Value {
    let snapshot = scene.map(|scene| &scene.snapshot);
    let status = match snapshot {
        None => "scene_unavailable",
        Some(snapshot) if snapshot.self_chat_sources.is_none() => "source_unavailable",
        Some(_) => "ok",
    };
    serde_json::json!({
        "query": "chat_sources",
        "status": status,
        "source": snapshot.map(|_| "published_scene_snapshot"),
        "protocol_version": kuluu_snapshot::PROTOCOL_VERSION,
        "self_char_id": snapshot.and_then(|snapshot| snapshot.self_char_id),
        "zone_id": snapshot.and_then(|snapshot| snapshot.zone_id),
        "zone_generation": snapshot.map(|snapshot| snapshot.zone_generation),
        "self_chat_sources": snapshot.and_then(|snapshot| snapshot.self_chat_sources.as_ref()),
    })
}

#[cfg(test)]
async fn queued_chat_sources_response(
    queue: &Arc<Mutex<Vec<KeyMsg>>>,
    timeout: std::time::Duration,
) -> serde_json::Value {
    queued_state_query_response(queue, StateQuery::ChatSources, timeout).await
}

#[cfg(test)]
async fn queued_world_input_response(
    queue: &Arc<Mutex<Vec<KeyMsg>>>,
    timeout: std::time::Duration,
) -> serde_json::Value {
    queued_state_query_response(queue, StateQuery::WorldInput, timeout).await
}

async fn queued_state_query_response(
    queue: &Arc<Mutex<Vec<KeyMsg>>>,
    query: StateQuery,
    timeout: std::time::Duration,
) -> serde_json::Value {
    let (reply, receiver) = tokio::sync::oneshot::channel();
    {
        let Ok(mut queue) = queue.try_lock() else {
            return failed_query::response(query, "queue_unavailable");
        };
        queue.push(match query {
            StateQuery::ChatSources => KeyMsg::ReadChatSources(reply),
            StateQuery::WorldInput => KeyMsg::ReadWorldInput(reply),
            StateQuery::ZoneLod(placement) => KeyMsg::ReadZoneLod(placement, reply),
            StateQuery::ParticleCensus { filter, elements } => {
                KeyMsg::ReadParticleCensus(filter, elements, reply)
            }
            StateQuery::DistortionDraws => KeyMsg::ReadDistortionDraws(Draw::Haze, reply),
            StateQuery::EffectDraws => KeyMsg::ReadDistortionDraws(Draw::Effects, reply),
            StateQuery::SunScreen => KeyMsg::ReadDistortionDraws(Draw::SunScreen, reply),
            StateQuery::MoonScreen => KeyMsg::ReadDistortionDraws(Draw::MoonScreen, reply),
            StateQuery::ModelDraws => KeyMsg::ReadDistortionDraws(Draw::ModelDraws, reply),
            StateQuery::ActorJoints(id) => {
                KeyMsg::ReadDistortionDraws(Draw::ActorJoints(id), reply)
            }
            StateQuery::TransportPose => KeyMsg::ReadDistortionDraws(Draw::TransportPoses, reply),
            StateQuery::PointLights => KeyMsg::ReadDistortionDraws(Draw::PointLights, reply),
            StateQuery::FogRange => KeyMsg::ReadDistortionDraws(Draw::FogRange, reply),
            StateQuery::ScreenColour => KeyMsg::ReadDistortionDraws(Draw::ScreenColour, reply),
            StateQuery::MenuStack => KeyMsg::ReadMenuStack(false, reply),
            StateQuery::UnityInfo => KeyMsg::ReadMenuStack(true, reply),
            StateQuery::Recasts => KeyMsg::ReadScene(scene_reads::Read::Recasts, reply),
            StateQuery::Entities => KeyMsg::ReadScene(scene_reads::Read::Entities, reply),
            StateQuery::EventState => KeyMsg::ReadScene(scene_reads::Read::EventState, reply),
            StateQuery::ChatLog { since, limit } => {
                KeyMsg::ReadScene(scene_reads::Read::ChatLog { since, limit }, reply)
            }
            StateQuery::Config => KeyMsg::ReadScene(scene_reads::Read::Config, reply),
            StateQuery::ClockHold => KeyMsg::ReadScene(scene_reads::Read::ClockHold, reply),
            StateQuery::EventActors => KeyMsg::ReadScene(scene_reads::Read::EventActors, reply),
            StateQuery::RoutineClock => KeyMsg::ReadScene(scene_reads::Read::RoutineClock, reply),
            StateQuery::RoutineCensus(filter) => {
                KeyMsg::ReadScene(scene_reads::Read::RoutineCensus(filter), reply)
            }
            StateQuery::BodyOverlay => KeyMsg::ReadScene(scene_reads::Read::BodyOverlay, reply),
            StateQuery::Rumble(clear) => KeyMsg::ReadRumble(clear, reply),
        });
    }
    match tokio::time::timeout(timeout, receiver).await {
        Ok(Ok(response)) => response,
        Ok(Err(_)) => failed_query::response(query, "cancelled"),
        Err(_) => failed_query::response(query, "timeout"),
    }
}

/// Optional typed outputs keep the input adapter usable without capture consumers.
#[derive(bevy::ecs::system::SystemParam)]
pub struct HostControlRequests<'w, 's> {
    rumble: Option<ResMut<'w, rumble::Trace>>,
    selections: Option<ResMut<'w, SelectByIdQueue>>,
    captures: Option<ResMut<'w, Messages<super::screenshot::ScreenshotRequest>>>,
    bursts: Option<ResMut<'w, Messages<super::screenshot::capture_burst::BurstRequest>>>,
    closes: Option<ResMut<'w, Messages<bevy::window::WindowCloseRequested>>>,
    echoes: Option<ResMut<'w, Messages<kuluu_render::ToastEvent>>>,
    zone_lod: Option<Res<'w, kuluu_render::zone_lod_readout::ZoneLodReadout>>,
    lock_on: Option<Res<'w, kuluu_render::lock_on::LockOn>>,
    death_prompt: Option<Res<'w, kuluu_render::hud::death_prompt::DeathPromptSelection>>,
    yes_no: Option<Res<'w, kuluu_render::hud::yes_no_prompt::YesNoPrompt>>,
    particles: Option<Res<'w, kuluu_render::particle_sim::ParticleSimulator>>,
    distortion: Option<Res<'w, kuluu_render::distortion_pass::DistortionDrawLog>>,
    rings: Option<Res<'w, kuluu_render::distortion_ring::RingDrawLog>>,
    live_distortion: Option<Res<'w, kuluu_render::distortion_pass::ActiveDistortion>>,
    frame: Option<Res<'w, bevy::diagnostic::FrameCount>>,
    menu: Option<Res<'w, kuluu_render::hud::menu::DynamicMenu>>,
    unity_info: Option<Res<'w, kuluu_render::hud::unity_info::UnityInfoView>>,
    config_values: Option<Res<'w, kuluu_render::hud::config_page::ConfigFieldValues>>,
    config_cursors: Option<Res<'w, kuluu_render::hud::config_submenu::ConfigListCursors>>,
    gm_tell: Option<Res<'w, kuluu_render::hud::gm_tell::GmTellQueue>>,
    graphics: Option<Res<'w, kuluu_render::graphics_settings::GraphicsSettings>>,
    pose: Option<ResMut<'w, CameraPoseOverride>>,
    view_fov: Option<ResMut<'w, kuluu_render::ViewFov>>,
    sky: Option<Res<'w, kuluu_render::sun_moon::VanaSky>>,
    dat_celestials: Option<Res<'w, kuluu_render::sun_moon::DatCelestials>>,
    moon_discs: Query<'w, 's, &'static Visibility, With<kuluu_render::sun_moon::MoonDisc>>,
    vana_clock: Option<Res<'w, kuluu_render::vana_time::VanaClock>>,
    routine_clock: Option<Res<'w, kuluu_render::scheduler_runtime::RoutineClock>>,
    routine_census: Option<Res<'w, kuluu_render::scheduler_runtime::RoutineCensus>>,
    time: Option<Res<'w, Time>>,
    models: model_draws::Scene<'w, 's>,
    joints: actor_joints::Scene<'w, 's>,
    overlays: body_overlay::Scene<'w, 's>,
    event_fields: Query<
        'w,
        's,
        (
            &'static kuluu_render::components::WorldEntity,
            Option<&'static kuluu_render::components::EventActorFields>,
        ),
    >,
    screen_colour: screen_colour::Reads<'w, 's>,
    weather: Option<Res<'w, kuluu_render::weather::ZoneWeather>>,
    weather_transition: Option<Res<'w, kuluu_render::weather_transition::WeatherTransition>>,
    model_ready: kuluu_render::ffxi_actor_render::ModelReadyMarks<'w, 's>,
    point_lights: Option<Res<'w, kuluu_render::zone_point_lights::ActiveSceneLights>>,
    zone_lighting: Option<Res<'w, kuluu_render::ffxi_zone_material::ZoneGlobalLighting>>,
    clipping: Option<Res<'w, kuluu_render::dat_mzb::ClippingPlane>>,
    sound_gains: Option<Res<'w, kuluu_render::audio::EventSoundGains>>,
    audio_mute: Option<Res<'w, kuluu_render::audio::AudioMuteState>>,
    ambient_bed: Option<Res<'w, kuluu_render::audio::ZoneAmbientBed>>,
    transports: Query<
        'w,
        's,
        (
            &'static kuluu_render::components::WorldEntity,
            &'static kuluu_render::transport::RenderedTransportPose,
        ),
    >,
    near_fades: Query<
        'w,
        's,
        (
            &'static kuluu_render::components::WorldEntity,
            &'static kuluu_render::near_camera_fade::NearCameraFade,
        ),
    >,
    zone_camera: Query<
        'w,
        's,
        (&'static Camera, &'static GlobalTransform),
        With<kuluu_render::weather::ZoneViewCamera>,
    >,
}

/// First: drain the queue into global `KeyboardInput` events so every
/// Update-phase consumer (launcher screens, in-game input, text buffers) sees
/// the same frame's synthetic presses. A tap is a press now plus its release
/// re-queued one frame later; holds are explicit down/up messages from the
/// driver. Window-dependent requests wait for a primary window; preceding state queries can read without it.
pub fn key_drive_system(
    mut events: MessageWriter<KeyboardInput>,
    mut injection: Injection,
    queue: Res<KeyDriveQueue>,
    mut windows: Query<(Entity, Option<&mut Window>), With<PrimaryWindow>>,
    mut cursor_events: Option<ResMut<Messages<bevy::window::CursorMoved>>>,
    mut motion_events: Option<ResMut<Messages<bevy::input::mouse::MouseMotion>>>,
    mut button_events: Option<ResMut<Messages<bevy::input::mouse::MouseButtonInput>>>,
    mut wheel_events: Option<ResMut<Messages<bevy::input::mouse::MouseWheel>>>,
    mut window_events: Option<ResMut<Messages<bevy::window::WindowEvent>>>,
    mut controls: HostControlRequests,
    scene: Option<Res<kuluu_render::SceneState>>,
    target: Option<Res<kuluu_render::Target>>,
    mut mode: Option<ResMut<kuluu_render::InputMode>>,
    phase: Option<Res<State<super::AppPhase>>>,
    mut chase: Option<ResMut<kuluu_render::ChaseCamera>>,
    cameras: Query<(&Transform, Option<&Projection>), With<kuluu_render::OperatorCamera>>,
) {
    let mut primary = windows.single_mut().ok();
    let batch = match queue.0.lock() {
        Ok(mut q) => std::mem::take(&mut *q),
        Err(_) => return,
    };

    // A tap's release half is deferred one frame (re-queued below): bevy_input
    // folds a same-frame press+release into a net no-op, so `just_pressed`
    // consumers never see the edge. Real keys span at least two frames.
    let mut deferred: Vec<KeyMsg> = Vec::new();
    let mut batch = batch.into_iter();
    while let Some(msg) = batch.next() {
        if let KeyMsg::ReadChatSources(reply) = msg {
            let _ = reply.send(chat_sources_response(scene.as_deref()));
            continue;
        }
        if let KeyMsg::ReadWorldInput(reply) = msg {
            let view = cameras.iter().next();
            let reading = world_input::full_reading(
                (scene.as_deref(), target.as_deref(), mode.as_deref()),
                phase.as_deref().map(State::get),
                view.map(|(view, _)| (view, chase.as_deref())),
                view.and_then(|(_, projection)| projection),
                &controls,
            );
            let _ = reply.send(reading);
            continue;
        }
        if let KeyMsg::ReadZoneLod(placement, reply) = msg {
            let _ = reply.send(zone_lod::response(controls.zone_lod.as_deref(), placement));
            continue;
        }
        if let KeyMsg::ReadParticleCensus(filter, elements, reply) = msg {
            let frame = controls.frame.as_deref().map(|f| f.0);
            let _ = reply.send(particle_census::response(
                controls.particles.as_deref(),
                controls.live_distortion.as_deref(),
                frame,
                filter,
                elements,
            ));
            continue;
        }
        if let KeyMsg::ReadMenuStack(unity, reply) = msg {
            let s = scene.as_deref();
            let _ = reply.send(menu_stack::reading(mode.as_deref(), &controls, unity, s));
            continue;
        }
        if let KeyMsg::ReadScene(read, reply) = msg {
            let _ = reply.send(read.reply(scene.as_deref(), &controls));
            continue;
        }
        if matches!(msg, KeyMsg::MenuCursorReset) {
            if let Some(mode) = mode.as_deref_mut() {
                menu_stack::reset_top_cursor(mode);
            }
            continue;
        }
        if let KeyMsg::ReadDistortionDraws(read, reply) = msg {
            let _ = reply.send(effect_draws::reading(read, &controls));
            continue;
        }
        if let KeyMsg::ReadRumble(clear, reply) = msg {
            if let Some(trace) = controls.rumble.as_mut() {
                if reply.send(trace.response()).is_ok() && clear {
                    trace.clear();
                }
            } else {
                let _ = reply.send(failed_query::response(
                    StateQuery::Rumble(clear),
                    "unavailable",
                ));
            }
            continue;
        }
        if matches!(msg, KeyMsg::Query(_)) {
            continue;
        }
        if let KeyMsg::Camera(set) = msg {
            set.apply_to(chase.as_deref_mut(), controls.view_fov.as_deref_mut());
            continue;
        }
        if let KeyMsg::CameraPose(request) = msg {
            if let Some(pose) = controls.pose.as_deref_mut() {
                request.apply(pose, chase.as_deref());
            }
            continue;
        }
        if let KeyMsg::Echo(text) = msg {
            if let Some(echoes) = controls.echoes.as_mut() {
                echoes.write(kuluu_render::ToastEvent {
                    line: kuluu_snapshot::ChatLine {
                        channel: kuluu_snapshot::ChatChannel::Echo,
                        text,
                        ..Default::default()
                    },
                });
            }
            continue;
        }
        if matches!(
            msg,
            KeyMsg::Injection(Request::PadDisconnect | Request::PeerReset | Request::Reset)
        ) {
            if let Some(trace) = controls.rumble.as_mut() {
                trace.clear();
            }
        }
        if matches!(msg, KeyMsg::Injection(Request::PeerReset)) {
            injection.reset_peer(&mut events);
            continue;
        }
        if matches!(msg, KeyMsg::Injection(Request::Reset)) {
            injection.reset(&mut events);
            continue;
        }
        let Some((window, window_state)) = primary.as_mut() else {
            deferred.push(msg);
            deferred.extend(batch.by_ref());
            break;
        };
        let window = *window;
        match msg {
            KeyMsg::Echo(_)
            | KeyMsg::Camera(_)
            | KeyMsg::CameraPose(_)
            | KeyMsg::Query(_)
            | KeyMsg::ReadChatSources(_)
            | KeyMsg::ReadRumble(_, _)
            | KeyMsg::ReadWorldInput(_)
            | KeyMsg::ReadZoneLod(..)
            | KeyMsg::ReadParticleCensus(..)
            | KeyMsg::MenuCursorReset
            | KeyMsg::ReadMenuStack(..)
            | KeyMsg::ReadScene(..)
            | KeyMsg::ReadDistortionDraws(..) => unreachable!(),
            KeyMsg::SelectTarget(to, reply) => select_target::enqueue(&mut controls, to, reply),
            KeyMsg::Resize(size) => {
                if let Some(window_state) = window_state.as_mut() {
                    window_state.resolution.set(size.x as f32, size.y as f32);
                }
            }
            KeyMsg::Screenshot(path) => {
                if let Some(requests) = controls.captures.as_mut() {
                    requests.write(super::screenshot::ScreenshotRequest::keydrive(path));
                }
            }
            KeyMsg::CaptureBurst(request) => {
                if let Some(requests) = controls.bursts.as_mut() {
                    requests.write(request);
                }
            }
            KeyMsg::Close => {
                if let Some(requests) = controls.closes.as_mut() {
                    let event = bevy::window::WindowCloseRequested { window };
                    requests.write(event.clone());
                    if let Some(events) = window_events.as_mut() {
                        events.write(bevy::window::WindowEvent::WindowCloseRequested(event));
                    }
                }
            }
            KeyMsg::Cursor(position) => {
                if let (Some(window_state), Some(events)) =
                    (window_state.as_mut(), cursor_events.as_mut())
                {
                    let delta = window_state
                        .cursor_position()
                        .map(|previous| position - previous);
                    window_state.set_cursor_position(Some(position));
                    let event = bevy::window::CursorMoved {
                        window,
                        position,
                        delta,
                    };
                    events.write(event.clone());
                    if let Some(events) = window_events.as_mut() {
                        events.write(bevy::window::WindowEvent::CursorMoved(event));
                    }
                }
            }
            KeyMsg::Motion(delta) => {
                if let Some(events) = motion_events.as_mut() {
                    let event = bevy::input::mouse::MouseMotion { delta };
                    events.write(event);
                    if let Some(events) = window_events.as_mut() {
                        events.write(bevy::window::WindowEvent::MouseMotion(event));
                    }
                }
            }
            KeyMsg::Wheel(lines) => {
                if let Some(events) = wheel_events.as_mut() {
                    let event = bevy::input::mouse::MouseWheel {
                        unit: bevy::input::mouse::MouseScrollUnit::Line,
                        x: lines.x,
                        y: lines.y,
                        window,
                        phase: bevy::input::touch::TouchPhase::Moved,
                    };
                    events.write(event);
                    if let Some(events) = window_events.as_mut() {
                        events.write(bevy::window::WindowEvent::MouseWheel(event));
                    }
                }
            }
            KeyMsg::MouseButton(button, state) => {
                if let Some(events) = button_events.as_mut() {
                    let event = bevy::input::mouse::MouseButtonInput {
                        button,
                        state,
                        window,
                    };
                    events.write(event);
                    if let Some(events) = window_events.as_mut() {
                        events.write(bevy::window::WindowEvent::MouseButtonInput(event));
                    }
                }
            }
            KeyMsg::Injection(request) => {
                let is_chord = matches!(request, Request::Chord(_));
                injection.apply(request, &mut events, window, &mut deferred);
                if is_chord {
                    deferred.extend(batch.by_ref());
                }
            }
            KeyMsg::Tap(name) => {
                if let Some((kc, lk)) = KeyMsg::resolve(&name) {
                    injection.key(&mut events, window, kc, lk, ButtonState::Pressed);
                    deferred.push(KeyMsg::Release(name));
                }
            }
            KeyMsg::Press(name) => {
                if let Some((kc, lk)) = KeyMsg::resolve(&name) {
                    injection.key(&mut events, window, kc, lk, ButtonState::Pressed);
                } else {
                    tracing::warn!(%name, "FFXI_KEY_DRIVE: unknown key name");
                }
            }
            KeyMsg::Release(name) => {
                if let Some((kc, lk)) = KeyMsg::resolve(&name) {
                    injection.key(&mut events, window, kc, lk, ButtonState::Released);
                } else {
                    tracing::warn!(%name, "FFXI_KEY_DRIVE: unknown key name");
                }
            }
            // One character per frame, as a typist delivers them: the first character's
            // consumer (a `/` opening chat) runs before the next one arrives, so later letters
            // land in the chat line instead of firing world shortcuts such as V. Everything
            // queued behind the text waits for it.
            KeyMsg::Type(text) => {
                let mut chars = text.chars();
                if let Some(c) = chars.next() {
                    let (code, key) = typed_key_parts(c);
                    injection.track(window, code, key, ButtonState::Pressed);
                    write_tap_char(&mut events, window, c, &mut deferred);
                }
                let rest = chars.as_str();
                if !rest.is_empty() {
                    deferred.push(KeyMsg::Type(rest.to_owned()));
                }
                deferred.extend(batch.by_ref());
            }
            KeyMsg::TypedRelease(c) => {
                let (code, key) = typed_key_parts(c);
                injection.track(window, code, key, ButtonState::Released);
                write_typed_release(&mut events, window, c);
            }
        }
    }
    // Ahead of anything the listener queued during this frame, so driver order holds.
    if !deferred.is_empty() {
        if let Ok(mut q) = queue.0.lock() {
            if q.iter()
                .any(|msg| matches!(msg, KeyMsg::Injection(Request::PeerReset)))
            {
                deferred.retain(|msg| !matches!(msg, KeyMsg::Injection(Request::Chord(_))));
            }
            q.splice(0..0, deferred);
        }
    }
}

fn write_state(
    events: &mut MessageWriter<KeyboardInput>,
    window: Entity,
    kc: KeyCode,
    lk: Key,
    state: ButtonState,
) {
    events.write(KeyboardInput {
        key_code: kc,
        logical_key: lk,
        state,
        text: None,
        repeat: false,
        window,
    });
}

/// Type one character as a tap: press now, release re-queued one frame later
/// (same two-frame edge rule as [write_tap]). The logical `Key::Character` delivers the glyph to
/// raw-event handlers (chat buffers, launcher text fields); see [typed_key_parts] for the code.
fn write_tap_char(
    events: &mut MessageWriter<KeyboardInput>,
    window: Entity,
    c: char,
    deferred: &mut Vec<KeyMsg>,
) {
    let (kc, lk) = typed_key_parts(c);
    events.write(KeyboardInput {
        key_code: kc,
        logical_key: lk,
        state: ButtonState::Pressed,
        text: Some(std::iter::once(c).collect()),
        repeat: false,
        window,
    });
    deferred.push(KeyMsg::TypedRelease(c));
}

/// Releases the typed key without text. Text widgets insert from the press;
/// raw input consumers receive the same logical glyph on both edges.
fn write_typed_release(events: &mut MessageWriter<KeyboardInput>, window: Entity, c: char) {
    let (kc, lk) = typed_key_parts(c);
    events.write(KeyboardInput {
        key_code: kc,
        logical_key: lk,
        state: ButtonState::Released,
        text: None,
        repeat: false,
        window,
    });
}

/// Typed text must not work bindings: a reference observation (kuluu-next-n2df.5) found that text
/// input events move and turn nothing. So only `/`, which opens the chat line, keeps its physical
/// code; every other glyph is carried by the logical key.
fn typed_key_parts(c: char) -> (KeyCode, Key) {
    let code = if c == '/' {
        KeyCode::Slash
    } else {
        KeyCode::Unidentified(NativeKeyCode::Unidentified)
    };
    (code, Key::Character(c.to_string().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_numpad_digit_resolves_to_its_physical_key() {
        let digits = [
            KeyCode::Numpad0,
            KeyCode::Numpad1,
            KeyCode::Numpad2,
            KeyCode::Numpad3,
            KeyCode::Numpad4,
            KeyCode::Numpad5,
            KeyCode::Numpad6,
            KeyCode::Numpad7,
            KeyCode::Numpad8,
            KeyCode::Numpad9,
        ];
        for (digit, physical) in digits.into_iter().enumerate() {
            assert_eq!(
                KeyMsg::resolve(&format!("Numpad{digit}")),
                Some((physical, Key::Character(digit.to_string().into())))
            );
        }
    }

    #[test]
    fn enter_taps_keep_physical_identity_and_release_after_one_frame() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .add_plugins(KeyDrivePlugin::default());
        app.world_mut().spawn(PrimaryWindow);
        for (name, physical, other) in [
            ("Enter", KeyCode::Enter, KeyCode::NumpadEnter),
            ("Return", KeyCode::Enter, KeyCode::NumpadEnter),
            ("NumpadEnter", KeyCode::NumpadEnter, KeyCode::Enter),
        ] {
            assert_eq!(KeyMsg::resolve(name), Some((physical, Key::Enter)));
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .push(KeyMsg::from_json_line(&format!(r#"{{"key":"{name}"}}"#)).unwrap());
            app.update();
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert!(keys.just_pressed(physical));
            assert!(keys.pressed(physical));
            assert!(!keys.pressed(other));
            app.update();
            let keys = app.world().resource::<ButtonInput<KeyCode>>();
            assert!(keys.just_released(physical));
            assert!(!keys.pressed(physical));
            assert!(!keys.pressed(other));
            assert!(app
                .world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .is_empty());
        }
        assert!(KeyMsg::resolve("numpadunknown").is_none());
    }

    #[test]
    fn mouse_driver_reaches_gesture_collection_and_releases_cleanly() {
        use kuluu_render::{InputMode, MousePlugin, MousePointer, SceneState};
        let queue = Arc::new(Mutex::new(Vec::new()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .add_message::<bevy::window::CursorMoved>()
            .add_message::<bevy::window::WindowEvent>()
            .insert_resource(KeyDriveQueue(queue.clone()))
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .add_plugins((KeyDrivePlugin::default(), MousePlugin));
        app.world_mut().spawn((
            PrimaryWindow,
            Window::default(),
            bevy::window::CursorOptions::default(),
        ));
        let send = |line| {
            queue
                .lock()
                .unwrap()
                .push(KeyMsg::from_json_line(line).unwrap())
        };
        send(r#"{"cursor":[100,100]}"#);
        send(r#"{"button":"left","down":true}"#);
        app.update();
        assert!(!app.world().resource::<MousePointer>().left_dragged);
        send(r#"{"cursor":[120,100]}"#);
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert!(pointer.left_dragged);
        assert_eq!(pointer.delta, Vec2::ZERO);
        send(r#"{"motion":[12,-6]}"#);
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert_eq!(pointer.delta, Vec2::new(12.0, -6.0));
        assert_eq!(pointer.cursor_pos, Some(Vec2::new(120.0, 100.0)));
        send(r#"{"button":"left","up":true}"#);
        send(r#"{"wheel":[0,-2]}"#);
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert_eq!(pointer.delta, Vec2::ZERO);
        assert_eq!(pointer.wheel, -2.0, "the wheel reaches the pointer");
        assert!(!pointer.left);
        assert!(!pointer.left_dragged);
        assert!(pointer.left_released_after_drag);
        app.update();
        assert!(
            !app.world()
                .resource::<MousePointer>()
                .left_released_after_drag
        );
        for invalid in [
            r#"{"cursor":[1]}"#,
            r#"{"cursor":[1e100,2]}"#,
            r#"{"motion":[1]}"#,
            r#"{"motion":[1e100,2]}"#,
            r#"{"motion":[1,2],"cursor":[1,2]}"#,
            r#"{"button":"left"}"#,
            r#"{"button":"extra","up":true}"#,
            r#"{"button":"left","down":true,"up":true}"#,
            r#"{"wheel":[0]}"#,
            r#"{"wheel":[0,21]}"#,
            r#"{"wheel":[-20.5,0]}"#,
        ] {
            assert!(KeyMsg::from_json_line(invalid).is_none());
        }
    }

    /// An app with the key drive and the world control handlers that read its keys.
    pub(super) fn control_handler_app(
        queue: Arc<Mutex<Vec<KeyMsg>>>,
        bindings: kuluu_render::keybinds::Bindings,
    ) -> App {
        control_handler_app_with_commands(queue, bindings).0
    }

    /// [`control_handler_app`] that also returns the commands sent to the session.
    pub(super) fn control_handler_app_with_commands(
        queue: Arc<Mutex<Vec<KeyMsg>>>,
        bindings: kuluu_render::keybinds::Bindings,
    ) -> (
        App,
        tokio::sync::mpsc::Receiver<kuluu_session::state::AgentCommand>,
    ) {
        use super::super::input::{handle_input_system, AutoRun, CommandTx};
        use super::super::screenshot::ScreenshotRequest;
        use super::super::target_selection::TargetSelectionPlugin;
        use super::super::AppPhase;
        use bevy::state::app::StatesPlugin;
        use kuluu_render::{
            CameraMode, CameraTransition, ChaseCamera, CursorLockRequest, InputMode, LockOn,
            SceneState, Target,
        };
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin, StatesPlugin))
            .insert_resource(KeyDriveQueue(queue))
            .insert_resource(bindings)
            .insert_resource(CommandTx(tx))
            .init_resource::<SyntheticInput>()
            .init_resource::<super::super::gamepad_input::PadPressed>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<AutoRun>()
            .init_resource::<CameraMode>()
            .init_resource::<ChaseCamera>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<LockOn>()
            .init_resource::<CameraTransition>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<super::super::input::WorldInputClaim>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .init_state::<AppPhase>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_message::<ScreenshotRequest>()
            .add_message::<super::super::player_screenshot::PlayerScreenshotRequest>()
            .add_message::<super::super::command_feedback::CommandFeedbackEmitted>()
            .add_systems(PreUpdate, key_drive_system)
            .add_systems(Update, handle_input_system)
            .add_plugins(TargetSelectionPlugin);
        app.insert_state(AppPhase::InGame);
        app.world_mut().spawn(PrimaryWindow);
        (app, rx)
    }

    /// A running event that holds the player takes the world target keys.
    #[test]
    fn an_event_that_holds_the_player_takes_the_target_keys() {
        use kuluu_render::keybinds::Preset;
        const SELF_ID: u32 = 0xE111_0001;
        // A Talk still waiting for its answer holds movement only.
        let talk_pending = kuluu_render::cutscene::CutsceneMode {
            control_lock: kuluu_snapshot::ControlLock {
                locked: true,
                pending_talk: Some(SELF_ID + 1),
            },
            ..Default::default()
        };
        let event = kuluu_render::cutscene::CutsceneMode::active_locked();
        for (cutscene, expected) in [(event, None), (talk_pending, Some(SELF_ID))] {
            let queue = Arc::new(Mutex::new(vec![KeyMsg::Press("F1".to_owned())]));
            let mut app = control_handler_app(queue, Preset::Standard.bindings());
            app.world_mut()
                .resource_mut::<kuluu_render::SceneState>()
                .snapshot
                .self_char_id = Some(SELF_ID);
            app.insert_resource(cutscene);
            app.update();
            assert_eq!(app.world().resource::<kuluu_render::Target>().id, expected);
        }
    }

    /// An open menu does not consume H, but a menu that takes typed text keeps it.
    #[test]
    fn the_lock_key_works_with_a_list_menu_open() {
        use kuluu_render::keybinds::Preset;
        use kuluu_render::{InputMode, LockOn, MenuKind, MenuStack, Target};
        use kuluu_session::state::AgentCommand;
        const MOB: u32 = 0x0100_0007;
        let cases = [
            (InputMode::World, true),
            (InputMode::Menu(MenuStack::root()), true),
            (InputMode::Menu(MenuStack::direct(MenuKind::Items)), true),
            (
                super::super::text_input::world_commands::fixture::engaged_list(),
                true,
            ),
            (InputMode::Menu(MenuStack::direct(MenuKind::Search)), false),
        ];
        for preset in [Preset::Standard, Preset::Compact2] {
            for (mode, works) in &cases {
                for (key, target) in [
                    ("h", Some(MOB)),
                    ("h", None),
                    ("numpad*", Some(MOB)),
                    ("numpad*", None),
                ] {
                    let queue = Arc::new(Mutex::new(vec![KeyMsg::Press(key.to_owned())]));
                    let (mut app, mut commands) =
                        control_handler_app_with_commands(queue, preset.bindings());
                    app.insert_resource(mode.clone());
                    app.world_mut().resource_mut::<Target>().id = target;
                    app.world_mut()
                        .resource_mut::<kuluu_render::SceneState>()
                        .snapshot
                        .entities
                        .push(super::super::text_input::text_tokens::tests::named_entity(
                            MOB, "Mob",
                        ));
                    app.update();
                    let locked = app.world().resource::<LockOn>().target_id;
                    let rests = matches!(commands.try_recv(), Ok(AgentCommand::Heal { .. }));
                    let case = format!("{preset:?} {mode:?} {key}");
                    assert_eq!(locked, target.filter(|_| *works), "{case}");
                    assert_eq!(rests, target.is_none() && *works, "{case}");
                }
            }
        }
    }

    #[test]
    fn injected_keys_reach_existing_control_handlers() {
        use super::super::player_screenshot::PlayerScreenshotRequest;
        use super::super::screenshot::ScreenshotRequest;
        use kuluu_render::keybinds::Preset;
        use kuluu_render::{SceneState, Target};

        const SELF_ID: u32 = 0xE111_0001;
        let cases = [
            ("F1", Some(SELF_ID)),
            ("F2", Some(SELF_ID + 1)),
            ("F3", Some(SELF_ID + 2)),
            ("F4", Some(SELF_ID + 3)),
            ("F5", Some(SELF_ID + 4)),
            ("F6", Some(SELF_ID + 5)),
        ];
        // The compact presets take screenshots on `[` (reference Key Assignment list).
        let screenshot_keys = |preset| match preset {
            Preset::Standard => ["PrintScreen", "prtsc", "prtscn"].as_slice(),
            _ => ["["].as_slice(),
        };
        for preset in [Preset::Standard, Preset::Compact1, Preset::Compact2] {
            let screenshot_cases = screenshot_keys(preset).iter().map(|&name| (name, None));
            for (name, expected_target) in cases.into_iter().chain(screenshot_cases) {
                let queue = Arc::new(Mutex::new(vec![KeyMsg::Press(name.to_owned())]));
                let mut app = control_handler_app(queue.clone(), preset.bindings());
                {
                    let mut scene = app.world_mut().resource_mut::<SceneState>();
                    scene.snapshot.self_char_id = Some(SELF_ID);
                    scene.snapshot.party = (0..6)
                        .map(|slot| kuluu_snapshot::PartyMember {
                            id: SELF_ID + slot,
                            act_index: 0,
                            name: None,
                            hp: 0,
                            mp: 0,
                            tp: 0,
                            hp_pct: 0,
                            mp_pct: 0,
                            zone_no: 0,
                            main_job: 0,
                            main_job_lv: 0,
                            sub_job: 0,
                            sub_job_lv: 0,
                            is_party_leader: false,
                            is_alliance_leader: false,
                            party_no: 0,
                            is_level_sync: false,
                            in_mog_house: false,
                        })
                        .collect();
                }
                app.update();
                app.update();
                assert_eq!(app.world().resource::<Target>().id, expected_target);
                // The screenshot key reaches the player album request; it never asks for a
                // host capture.
                assert_eq!(
                    app.world()
                        .resource::<Messages<PlayerScreenshotRequest>>()
                        .len(),
                    usize::from(expected_target.is_none()),
                );
                assert!(app
                    .world()
                    .resource::<Messages<ScreenshotRequest>>()
                    .is_empty());
                app.world_mut()
                    .resource_mut::<Messages<PlayerScreenshotRequest>>()
                    .clear();
                queue.lock().unwrap().push(KeyMsg::Release(name.to_owned()));
                app.update();
                app.update();
                let keys = app.world().resource::<ButtonInput<KeyCode>>();
                assert!(!keys.pressed(KeyMsg::resolve(name).unwrap().0));
                assert_eq!(app.world().resource::<Target>().id, expected_target);
                assert!(app
                    .world()
                    .resource::<Messages<ScreenshotRequest>>()
                    .is_empty());
            }
        }
    }

    /// The compact keyboards' Ctrl and Alt letter chords reach the world
    /// handler through injected modifier chords and open the observed window
    /// or chat line; the Full layout ignores them.
    #[test]
    fn injected_chords_open_the_reference_windows_and_chat_lines() {
        use kuluu_render::keybinds::Preset;
        use kuluu_render::{InputMode, MenuKind};
        let windows = [
            ("i", MenuKind::Items),
            ("m", MenuKind::Magic),
            ("j", MenuKind::Abilities),
            ("w", MenuKind::Abilities),
            ("b", MenuKind::Abilities),
            ("e", MenuKind::Equipment),
        ];
        let chat = [
            ("s", "/say "),
            ("p", "/party "),
            ("t", "/tell "),
            ("l", "/linkshell "),
            ("r", "/tell "),
            ("u", "/unity "),
            ("x", "/linkshell2 "),
            ("q", "/assiste "),
        ];
        let chord = |key: &str, modifier: &str| {
            KeyMsg::from_json_line(&format!(r#"{{"key":"{key}","modifiers":["{modifier}"]}}"#))
                .unwrap()
        };
        for preset in [Preset::Compact1, Preset::Compact2, Preset::Standard] {
            for modifier in ["ctrl", "alt"] {
                for (key, kind) in windows {
                    let queue = Arc::new(Mutex::new(vec![chord(key, modifier)]));
                    let mut app = control_handler_app(queue, preset.bindings());
                    app.update();
                    app.update();
                    let mode = app.world().resource::<InputMode>();
                    match (preset, mode) {
                        (Preset::Standard, InputMode::World) => {}
                        (_, InputMode::Menu(stack)) => {
                            assert_eq!(stack.current().map(|l| l.kind), Some(kind));
                            assert_eq!(stack.levels.len(), 2);
                        }
                        _ => panic!("{preset:?} {modifier}+{key}: unexpected mode"),
                    }
                }
                for (key, prefix) in chat {
                    let queue = Arc::new(Mutex::new(vec![chord(key, modifier)]));
                    let mut app = control_handler_app(queue, preset.bindings());
                    app.update();
                    app.update();
                    match (preset, app.world().resource::<InputMode>()) {
                        (Preset::Standard, InputMode::World) => {}
                        (_, InputMode::Chat(buffer)) => {
                            assert_eq!(buffer.text, prefix, "{preset:?} {modifier}+{key}");
                            assert!(
                                buffer.swallow_key.is_some(),
                                "the chord letter is not typed"
                            );
                        }
                        _ => panic!("{preset:?} {modifier}+{key}: unexpected mode"),
                    }
                }
            }
        }
    }

    #[derive(Resource, Default)]
    struct Seen(Vec<(KeyCode, ButtonState)>);

    /// Each update's (key, state) presses and releases, in write order.
    fn typed_frames(lines: &[&str], updates: usize) -> Vec<Vec<(KeyCode, ButtonState)>> {
        let queue = Arc::new(Mutex::new(
            lines
                .iter()
                .map(|l| KeyMsg::from_json_line(l).unwrap())
                .collect::<Vec<_>>(),
        ));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .insert_resource(KeyDriveQueue(queue))
            .init_resource::<Seen>()
            .add_systems(First, key_drive_system)
            .add_systems(
                Update,
                |mut keys: MessageReader<KeyboardInput>, mut seen: ResMut<Seen>| {
                    seen.0.extend(keys.read().map(|e| (e.key_code, e.state)));
                },
            );
        app.world_mut().spawn(PrimaryWindow);
        (0..updates)
            .map(|_| {
                app.update();
                std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
            })
            .collect()
    }

    // A `/` that opens chat has to be consumed before any later letter arrives, so the letters
    // land in the chat line.
    #[test]
    fn typed_text_presses_one_character_per_frame() {
        use ButtonState::{Pressed, Released};
        let inert = KeyCode::Unidentified(NativeKeyCode::Unidentified);
        let frames = typed_frames(&[r#"{"text":"/wW"}"#, r#"{"key":"Enter"}"#], 6);
        assert_eq!(
            frames,
            [
                vec![(KeyCode::Slash, Pressed)],
                vec![(KeyCode::Slash, Released), (inert, Pressed)],
                vec![(inert, Released), (inert, Pressed)],
                vec![(inert, Released), (KeyCode::Enter, Pressed)],
                vec![(KeyCode::Enter, Released)],
                vec![],
            ]
        );
    }

    // Unmapped and mapped glyphs ride the same inert physical key and keep their pacing.
    #[test]
    fn typed_unicode_keeps_its_glyphs_and_pacing() {
        let inert = KeyCode::Unidentified(NativeKeyCode::Unidentified);
        let frames = typed_frames(&[r#"{"text":"éa"}"#], 3);
        assert_eq!(frames[0], [(inert, ButtonState::Pressed)]);
        assert_eq!(
            frames[1],
            [
                (inert, ButtonState::Released),
                (inert, ButtonState::Pressed)
            ]
        );
        assert_eq!(frames[2], [(inert, ButtonState::Released)]);
    }

    /// The deferral half is internal: no driver line may mint one.
    #[test]
    fn typed_release_is_internal_only() {
        for line in [
            r#"{"key":"Enter"}"#,
            r#"{"key":"W","down":true}"#,
            r#"{"key":"w","up":true}"#,
            r#"{"text":"abc123"}"#,
        ] {
            assert!(
                !matches!(KeyMsg::from_json_line(line), Some(KeyMsg::TypedRelease(_))),
                "line {line} must not parse to TypedRelease"
            );
        }
    }

    #[test]
    fn resolve_function_and_screenshot_keys() {
        let function_keys = [
            ("F1", KeyCode::F1, Key::F1),
            ("F2", KeyCode::F2, Key::F2),
            ("F3", KeyCode::F3, Key::F3),
            ("F4", KeyCode::F4, Key::F4),
            ("F5", KeyCode::F5, Key::F5),
            ("F6", KeyCode::F6, Key::F6),
            ("F7", KeyCode::F7, Key::F7),
            ("F8", KeyCode::F8, Key::F8),
            ("F9", KeyCode::F9, Key::F9),
            ("F10", KeyCode::F10, Key::F10),
            ("F11", KeyCode::F11, Key::F11),
            ("F12", KeyCode::F12, Key::F12),
        ];
        for (name, physical, logical) in function_keys {
            assert_eq!(KeyMsg::resolve(name), Some((physical, logical)));
        }
        for name in ["PrintScreen", "prtsc", "prtscn"] {
            assert_eq!(
                KeyMsg::resolve(name),
                Some((KeyCode::PrintScreen, Key::PrintScreen))
            );
        }
        assert_eq!(KeyMsg::resolve("[").unwrap().0, KeyCode::BracketLeft);
        assert_eq!(KeyMsg::resolve("]").unwrap().0, KeyCode::BracketRight);
    }

    #[test]
    fn resolve_named_and_chars() {
        assert_eq!(KeyMsg::resolve("Enter").unwrap().0, KeyCode::Enter);
        let (kc, lk) = KeyMsg::resolve("w").unwrap();
        assert_eq!(kc, KeyCode::KeyW);
        match lk {
            Key::Character(s) => assert_eq!(s.as_str(), "w"),
            other => panic!("expected Character, got {other:?}"),
        }
        let (kc, _) = KeyMsg::resolve("7").unwrap();
        assert_eq!(kc, KeyCode::Digit7);
        assert_eq!(KeyMsg::resolve("Frobnicate"), None);
    }
}

#[cfg(test)]
mod host_control_tests {
    use super::*;
    use crate::view_native::{screenshot::ScreenshotRequest, AppPhase};
    use bevy::state::app::StatesPlugin;
    use bevy::window::{WindowCloseRequested, WindowPlugin};

    fn query_app(messages: Vec<KeyMsg>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, KeyDrivePlugin::default()))
            .insert_resource(KeyDriveQueue(Arc::new(Mutex::new(messages))));
        app
    }

    fn player_entity(id: u32, position: kuluu_snapshot::Position) -> kuluu_snapshot::Entity {
        serde_json::from_value(serde_json::json!({
            "id": id, "act_index": 0, "kind": "pc", "name": "Probe player",
            "pos": position.pos, "heading": position.heading,
            "speed": position.speed, "speed_base": position.speed_base,
            "hp_pct": null, "bt_target_id": 0,
        }))
        .unwrap()
    }

    #[test]
    fn launcher_query_preserves_backdrop_values_without_claiming_a_session_pose() {
        use kuluu_render::{InputMode, SceneState, Target};
        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![KeyMsg::ReadWorldInput(reply)]);
        app.add_plugins(StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(102);
        app.update();
        let response = receiver.try_recv().unwrap();
        assert_eq!(response["status"], "ok");
        assert_eq!(response["zone_id"], 102);
        assert!(response["published_self_pose"].is_object());
        assert_eq!(
            response["session"],
            serde_json::json!({
                "app_phase": "launcher", "published_stage": "idle", "status": "launcher",
                "self_char_id": null, "zone_id": null, "self_pose": null,
            })
        );
    }

    #[test]
    fn session_query_withholds_stale_player_views_during_connection_zone_and_disconnect_states() {
        use kuluu_render::{InputMode, SceneState, Target};
        use kuluu_snapshot::Stage;
        let mut app = query_app(Vec::new());
        app.add_plugins(StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos = serde_json::from_value(serde_json::json!({
            "pos": {"x":0.0,"y":0.0,"z":0.0}, "heading":0, "speed":0, "speed_base":0,
        }))
        .unwrap();
        let scenarios = [
            (
                AppPhase::Launcher,
                Stage::InZone,
                Some(7),
                Some(4),
                "launcher",
            ),
            (
                AppPhase::Connecting,
                Stage::InZone,
                Some(7),
                Some(4),
                "connecting",
            ),
            (
                AppPhase::InGame,
                Stage::Idle,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::Authenticating,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::LobbyHandshake,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::MapBootstrap,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::Zoning,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::Disconnected,
                Some(7),
                Some(4),
                "not_in_zone",
            ),
            (
                AppPhase::InGame,
                Stage::InZone,
                None,
                Some(4),
                "identity_unavailable",
            ),
            (
                AppPhase::InGame,
                Stage::InZone,
                Some(7),
                None,
                "zone_unavailable",
            ),
            (AppPhase::InGame, Stage::InZone, Some(7), Some(4), "in_zone"),
            (
                AppPhase::InGame,
                Stage::InZone,
                Some(8),
                Some(231),
                "in_zone",
            ),
            (
                AppPhase::Launcher,
                Stage::Disconnected,
                Some(8),
                Some(231),
                "launcher",
            ),
        ];
        for (phase, stage, identity, zone, status) in scenarios {
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(phase);
            app.update();
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.stage = stage;
                scene.snapshot.self_char_id = identity;
                scene.snapshot.zone_id = zone;
                let position = scene.snapshot.self_pos;
                scene.snapshot.entities = identity
                    .map(|id| player_entity(id, position))
                    .into_iter()
                    .collect();
            }
            let before =
                serde_json::to_value(&app.world().resource::<SceneState>().snapshot).unwrap();
            let (reply, mut receiver) = tokio::sync::oneshot::channel();
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .push(KeyMsg::ReadWorldInput(reply));
            app.update();
            let response = receiver.try_recv().unwrap();
            assert_eq!(response["session"]["status"], status);
            assert_eq!(
                response["session"]["published_stage"],
                serde_json::to_value(stage).unwrap()
            );
            assert_eq!(
                response["self_char_id"],
                serde_json::to_value(identity).unwrap()
            );
            assert_eq!(response["zone_id"], serde_json::to_value(zone).unwrap());
            assert_eq!(response["published_self_pose"], before["self_pos"]);
            if status == "in_zone" {
                assert_eq!(response["session"]["self_pose"], before["self_pos"]);
                assert_eq!(
                    response["session"]["self_char_id"],
                    response["self_char_id"]
                );
                assert_eq!(response["session"]["zone_id"], response["zone_id"]);
            } else {
                assert!(response["session"]["self_pose"].is_null());
                assert!(response["session"]["self_char_id"].is_null());
                assert!(response["session"]["zone_id"].is_null());
            }
            assert_eq!(
                serde_json::to_value(&app.world().resource::<SceneState>().snapshot).unwrap(),
                before
            );
            assert!(app.world().resource::<Messages<KeyboardInput>>().is_empty());
        }
    }

    #[test]
    fn session_pose_requires_the_identified_entity_without_rejecting_initial_zero_positions() {
        use kuluu_render::{InputMode, SceneState, Target};
        let mut scene = SceneState::default();
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.zone_id = Some(4);
        let target = Target::default();
        let mode = InputMode::World;
        for entity_id in [None, Some(8), Some(7)] {
            scene.snapshot.entities = entity_id
                .map(|id| player_entity(id, scene.snapshot.self_pos))
                .into_iter()
                .collect();
            let before = serde_json::to_value(&scene.snapshot).unwrap();
            let response = world_input_response(
                Some(&scene),
                Some(&target),
                Some(&mode),
                Some(&AppPhase::InGame),
                None,
            );
            assert_eq!(response["published_self_pose"], before["self_pos"]);
            assert_eq!(response["self_char_id"], 7);
            if entity_id == Some(7) {
                assert!(scene.snapshot.entities[0].position_update.is_none());
                assert_eq!(response["session"]["status"], "in_zone");
                assert_eq!(response["session"]["self_pose"], before["self_pos"]);
            } else {
                assert_eq!(response["session"]["status"], "entity_unavailable");
                assert!(response["session"]["self_pose"].is_null());
                assert!(response["session"]["self_char_id"].is_null());
            }
            assert_eq!(serde_json::to_value(&scene.snapshot).unwrap(), before);
        }
    }

    #[test]
    fn lock_on_json_reports_locked_flag_and_target() {
        use kuluu_render::lock_on::LockOn;
        let unavailable = lock_on_json(None);
        assert!(unavailable["locked"].is_null());
        assert!(unavailable["target_id"].is_null());
        let free = lock_on_json(Some(&LockOn::default()));
        assert_eq!(free["locked"], false);
        assert!(free["target_id"].is_null());
        let locked = lock_on_json(Some(&LockOn {
            target_id: Some(0x0100_0042),
            ..Default::default()
        }));
        assert_eq!(locked["locked"], true);
        assert_eq!(locked["target_id"], 0x0100_0042);
    }

    #[test]
    fn world_input_reports_the_camera_rotation_and_chase_rig() {
        use kuluu_render::{InputMode, SceneState, Target};
        let scene = SceneState::default();
        let target = Target::default();
        let mode = InputMode::World;
        let absent = world_input_response(Some(&scene), Some(&target), Some(&mode), None, None);
        assert!(absent["camera"].is_null());
        let rotation =
            bevy::math::Quat::from_rotation_y(0.5) * bevy::math::Quat::from_rotation_x(-0.25);
        let reading = CameraReading {
            chase_yaw: Some(0.5),
            chase_pitch: Some(0.25),
            chase_distance: Some(4.0),
            rotation,
            translation: bevy::math::Vec3::new(1.0, 2.0, 3.0),
        };
        let response = world_input_response(
            Some(&scene),
            Some(&target),
            Some(&mode),
            None,
            Some(reading),
        );
        let camera = &response["camera"];
        assert_eq!(camera["chase_distance"], 4.0);
        assert_eq!(
            camera["view_translation"],
            serde_json::json!([1.0, 2.0, 3.0])
        );
        let q = camera["view_rotation_quat_xyzw"].as_array().unwrap();
        assert!((q[1].as_f64().unwrap() - rotation.y as f64).abs() < 1e-6);
        let euler = camera["view_euler_yxz"].as_array().unwrap();
        assert!((euler[0].as_f64().unwrap() - 0.5).abs() < 1e-5);
        assert!((euler[1].as_f64().unwrap() + 0.25).abs() < 1e-5);
        assert_eq!(
            camera["view_rotation_matrix_cols"]
                .as_array()
                .unwrap()
                .len(),
            9
        );
        assert_eq!(response["status"], "ok");
    }

    #[test]
    fn queued_world_input_reads_the_operator_camera_transform() {
        use kuluu_render::{ChaseCamera, InputMode, OperatorCamera, SceneState, Target};
        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![KeyMsg::ReadWorldInput(reply)]);
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .insert_resource(InputMode::World)
            .insert_resource(ChaseCamera::default());
        // A scene camera route at focal 478.561 (cs 155 `w310`'s end) sets this fov.
        let fov = 2.0 * (192.0_f32 / 478.561).atan();
        app.world_mut().spawn((
            OperatorCamera,
            Transform::from_rotation(bevy::math::Quat::from_rotation_y(1.0)),
            Projection::Perspective(PerspectiveProjection { fov, ..default() }),
        ));
        app.update();
        let response = receiver.try_recv().unwrap();
        let camera = &response["camera"];
        assert_eq!(camera["chase_distance"], ChaseCamera::RESTING_STANDOFF);
        let euler = camera["view_euler_yxz"].as_array().unwrap();
        assert!((euler[0].as_f64().unwrap() - 1.0).abs() < 1e-5);
        let focal = camera["view_focal"].as_f64().unwrap();
        assert!((focal - 478.561).abs() < 0.01, "the drawn focal: {focal}");
    }

    #[test]
    fn missing_phase_or_scene_never_manufactures_a_session_publication() {
        use kuluu_render::{InputMode, SceneState, Target};
        let scene = SceneState::default();
        let target = Target::default();
        let mode = InputMode::World;
        let absent_phase =
            world_input_response(Some(&scene), Some(&target), Some(&mode), None, None);
        assert_eq!(absent_phase["status"], "ok");
        assert_eq!(absent_phase["session"]["status"], "phase_unavailable");
        assert!(absent_phase["session"]["app_phase"].is_null());
        assert!(absent_phase["session"]["self_pose"].is_null());
        let absent_scene = world_input_response(
            None,
            Some(&target),
            Some(&mode),
            Some(&AppPhase::InGame),
            None,
        );
        assert_eq!(absent_scene["session"]["status"], "scene_unavailable");
        assert!(absent_scene["session"]["published_stage"].is_null());
        assert!(absent_scene["session"]["self_pose"].is_null());
    }

    #[test]
    fn world_input_query_requires_one_strict_operation() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"world_input"}"#),
            Some(KeyMsg::Query(StateQuery::WorldInput))
        ));
        for line in [
            r#"{"query":"world_input","key":"Enter"}"#,
            r#"{"query":"world_input","resize":[960,600]}"#,
            r#"{"query":"world_input","close":true}"#,
            r#"{"query":"world_input","text":"a"}"#,
            r#"{"query":"world_input","screenshot":"x.png"}"#,
            r#"{"query":"world_input","cursor":[1,2]}"#,
            r#"{"query":"world_input","query":"world_input"}"#,
            r#"{"query":["world_input"]}"#,
            r#"{"query":"World_Input"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
        assert!(knob_query_reply(r#"{"query":"world_input"}"#, None).is_none());
    }

    #[test]
    fn queued_world_input_reads_actual_target_mode_entity_and_published_pose_without_mutation() {
        use kuluu_render::{InputMode, SceneState, Target};
        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![KeyMsg::ReadWorldInput(reply)]);
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .insert_resource(InputMode::Menu(kuluu_render::MenuStack::root()));
        app.world_mut().resource_mut::<Target>().id = Some(17723512);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(6);
            scene.snapshot.zone_id = Some(231);
            scene.snapshot.zone_generation = 4;
            scene.snapshot.self_pos.pos = kuluu_snapshot::Vec3 {
                x: 12.5,
                y: -2.0,
                z: 33.0,
            };
            scene.snapshot.self_pos.heading = 99;
            scene.snapshot.entities.push(
                serde_json::from_value(serde_json::json!({
                "id": 17723512, "act_index": 120, "kind": "npc", "name": "Observed NPC",
                    "pos": {"x": 1.0, "y": 2.0, "z": 3.0}, "heading": 0,
                    "hp_pct": null, "bt_target_id": 0,
                }))
                .unwrap(),
            );
        }
        let before = serde_json::to_value(&app.world().resource::<SceneState>().snapshot).unwrap();
        app.update();
        let response = receiver.try_recv().unwrap();
        assert_eq!(response["query"], "world_input");
        assert_eq!(response["status"], "ok");
        assert_eq!(
            response["protocol_version"],
            kuluu_snapshot::PROTOCOL_VERSION
        );
        assert_eq!(response["target"], serde_json::json!({"id": 17723512}));
        assert_eq!(response["input_mode"], "world");
        assert_eq!(response["selected_entity_status"], "resolved");
        assert_eq!(
            response["selected_entity"],
            serde_json::json!({"id": 17723512, "act_index": 120, "name": "Observed NPC"})
        );
        assert_eq!(response["self_char_id"], 6);
        assert_eq!(response["zone_id"], 231);
        assert_eq!(response["zone_generation"], 4);
        assert_eq!(response["published_self_pose"], before["self_pos"]);
        assert_eq!(
            response["source"],
            serde_json::json!({"target": "ecs_target", "input_mode": "ecs_input_mode", "scene": "published_scene_snapshot"})
        );
        assert_eq!(
            serde_json::to_value(&app.world().resource::<SceneState>().snapshot).unwrap(),
            before
        );
        assert_eq!(app.world().resource::<Target>().id, Some(17723512));
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<Messages<KeyboardInput>>().is_empty());
    }

    #[test]
    fn world_input_distinguishes_missing_resources_no_target_and_unresolved_entity() {
        use kuluu_render::{InputMode, SceneState, Target};
        for scene in [false, true] {
            for target in [false, true] {
                for mode in [false, true] {
                    let (reply, mut receiver) = tokio::sync::oneshot::channel();
                    let mut app = query_app(vec![KeyMsg::ReadWorldInput(reply)]);
                    if scene {
                        app.init_resource::<SceneState>();
                    }
                    if target {
                        app.init_resource::<Target>();
                    }
                    if mode {
                        app.insert_resource(InputMode::DeliveryBox);
                    }
                    app.update();
                    let response = receiver.try_recv().unwrap();
                    assert_eq!(
                        response["status"],
                        if scene && target && mode {
                            "ok"
                        } else {
                            "resources_unavailable"
                        }
                    );
                    assert_eq!(
                        response["target"],
                        if target {
                            serde_json::json!({"id":null})
                        } else {
                            serde_json::Value::Null
                        }
                    );
                    assert_eq!(
                        response["input_mode"],
                        if mode {
                            serde_json::json!("delivery_box")
                        } else {
                            serde_json::Value::Null
                        }
                    );
                    assert_eq!(
                        response["selected_entity_status"],
                        if target {
                            "no_target"
                        } else {
                            "target_unavailable"
                        }
                    );
                    assert!(response["selected_entity"].is_null());
                    assert_eq!(response["published_self_pose"].is_null(), !scene);
                    assert_eq!(response["source"]["target"].is_null(), !target);
                    assert_eq!(response["source"]["input_mode"].is_null(), !mode);
                    assert_eq!(response["source"]["scene"].is_null(), !scene);
                }
            }
        }
        let mode = InputMode::World;
        let target = Target { id: Some(123) };
        assert_eq!(
            world_input_response(None, Some(&target), Some(&mode), None, None)
                ["selected_entity_status"],
            "scene_unavailable"
        );
        let scene = SceneState::default();
        let response = world_input_response(Some(&scene), Some(&target), Some(&mode), None, None);
        assert_eq!(response["status"], "ok");
        assert_eq!(response["selected_entity_status"], "unresolved");
        assert_eq!(response["target"]["id"], 123);
        assert!(response["selected_entity"].is_null());
    }

    #[test]
    fn world_and_chat_queries_preserve_fifo_behind_typed_input() {
        let (world_reply, mut world_receiver) = tokio::sync::oneshot::channel();
        let (chat_reply, mut chat_receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![
            KeyMsg::Type("a".into()),
            KeyMsg::ReadWorldInput(world_reply),
            KeyMsg::ReadChatSources(chat_reply),
        ]);
        app.update();
        assert!(matches!(
            world_receiver.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
        assert_eq!(
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .len(),
            3
        );
        app.world_mut().spawn(PrimaryWindow);
        app.update();
        assert!(matches!(
            world_receiver.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
        app.update();
        assert_eq!(world_receiver.try_recv().unwrap()["query"], "world_input");
        assert_eq!(chat_receiver.try_recv().unwrap()["query"], "chat_sources");
        assert!(app
            .world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn world_input_queued_wait_times_out_or_cancels_with_explicit_null_state() {
        use std::future::Future;
        let queue = Arc::new(Mutex::new(Vec::new()));
        let response = queued_world_input_response(&queue, std::time::Duration::ZERO).await;
        assert_eq!(response["status"], "timeout");
        assert_eq!(response["query"], "world_input");
        assert!(response["source"].is_null());
        assert!(response["target"].is_null());
        assert!(response["input_mode"].is_null());
        assert!(response["selected_entity_status"].is_null());
        assert!(response["published_self_pose"].is_null());
        let KeyMsg::ReadWorldInput(reply) = queue.lock().unwrap().pop().unwrap() else {
            panic!("world read queued")
        };
        assert!(reply.is_closed());
        let mut waiting = std::pin::pin!(queued_world_input_response(
            &queue,
            std::time::Duration::from_secs(2)
        ));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(waiting.as_mut().poll(&mut context).is_pending());
        queue.lock().unwrap().clear();
        assert_eq!(waiting.await["status"], "cancelled");
    }

    #[test]
    fn world_input_queue_contention_returns_failure_without_blocking() {
        use std::future::Future;
        let queue = Arc::new(Mutex::new(Vec::new()));
        let held = queue.lock().unwrap();
        let mut request = std::pin::pin!(queued_world_input_response(
            &queue,
            std::time::Duration::from_secs(2)
        ));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let std::task::Poll::Ready(response) = request.as_mut().poll(&mut context) else {
            panic!("queue contention must not wait");
        };
        assert_eq!(response["status"], "queue_unavailable");
        assert!(response["source"].is_null());
        assert!(response["target"].is_null());
        assert!(held.is_empty());
    }

    #[test]
    fn chat_source_query_is_strict_and_does_not_replace_knob_queries() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"chat_sources"}"#),
            Some(KeyMsg::Query(StateQuery::ChatSources))
        ));
        for line in [
            r#"{"query":"chat_sources","key":"Enter"}"#,
            r#"{"query":"chat_sources","resize":[960,600]}"#,
            r#"{"query":"chat_sources","close":true}"#,
            r#"{"query":"chat_sources","screenshot":"frame.png"}"#,
            r#"{"query":"chat_sources","text":"abc"}"#,
            r#"{"query":"chat_sources","cursor":[1,2]}"#,
            r#"{"query":"chat_sources","query":"chat_sources"}"#,
            r#"{"query":["chat_sources"]}"#,
            r#"{"query":null,"key":"Enter"}"#,
            r#"{"query":true}"#,
            r#"{"query":"unknown"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
        assert!(knob_query_reply(r#"{"query":"chat_sources"}"#, None).is_none());
        assert!(knob_query_reply(r#"{"query":"knobs"}"#, None).is_some());
    }

    #[test]
    fn queued_chat_query_reads_current_published_source_without_primary_window() {
        use kuluu_snapshot::{
            ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource,
            ChatSourceValue, SelfChatSources,
        };
        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![KeyMsg::ReadChatSources(reply)]);
        app.init_resource::<kuluu_render::SceneState>();
        let source = SelfChatSources {
            self_id: 7,
            zone_generation: 3,
            epoch: 9,
            revision: 4,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::received(ChatLinkshellReference {
                    container: 0,
                    index: 1,
                }),
                item: ChatSourceValue::received(ChatLinkshellItem {
                    item_number: 513,
                    name: None,
                    metadata: ChatItemMetadata::Received([0; 24]),
                }),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::received(2),
            unity_ready: ChatSourceValue::received(true),
            unity_chat_preference: ChatSourceValue::initialized(0),
        };
        {
            let mut scene = app.world_mut().resource_mut::<kuluu_render::SceneState>();
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_id = Some(231);
            scene.snapshot.zone_generation = 3;
            scene.snapshot.self_chat_sources = Some(source.clone());
        }
        app.update();
        let response = receiver.try_recv().unwrap();
        assert_eq!(response["status"], "ok");
        assert_eq!(response["source"], "published_scene_snapshot");
        assert_eq!(
            response["protocol_version"],
            kuluu_snapshot::PROTOCOL_VERSION
        );
        assert_eq!(response["self_char_id"], 7);
        assert_eq!(response["zone_id"], 231);
        assert_eq!(response["zone_generation"], 3);
        assert_eq!(
            response["self_chat_sources"],
            serde_json::to_value(&source).unwrap()
        );
        assert_eq!(
            app.world()
                .resource::<kuluu_render::SceneState>()
                .snapshot
                .self_chat_sources,
            Some(source)
        );
        assert!(app.world().resource::<Messages<KeyboardInput>>().is_empty());
        assert!(app
            .world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn chat_query_distinguishes_missing_scene_from_missing_source() {
        for present in [false, true] {
            let (reply, mut receiver) = tokio::sync::oneshot::channel();
            let mut app = query_app(vec![KeyMsg::ReadChatSources(reply)]);
            if present {
                app.init_resource::<kuluu_render::SceneState>();
            }
            app.update();
            let response = receiver.try_recv().unwrap();
            assert_eq!(response.as_object().unwrap().len(), 8);
            assert_eq!(response["query"], "chat_sources");
            assert_eq!(
                response["status"],
                if present {
                    "source_unavailable"
                } else {
                    "scene_unavailable"
                }
            );
            assert_eq!(
                response["source"],
                if present {
                    serde_json::json!("published_scene_snapshot")
                } else {
                    serde_json::Value::Null
                }
            );
            assert!(response["self_char_id"].is_null());
            assert!(response["zone_id"].is_null());
            assert_eq!(
                response["zone_generation"],
                if present {
                    serde_json::json!(0)
                } else {
                    serde_json::Value::Null
                }
            );
            assert!(response["self_chat_sources"].is_null());
        }
    }

    #[test]
    fn chat_query_keeps_fifo_when_window_or_typed_input_is_pending() {
        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![
            KeyMsg::Press("enter".into()),
            KeyMsg::ReadChatSources(reply),
        ]);
        app.update();
        assert!(matches!(
            receiver.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
        assert_eq!(
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .len(),
            2
        );
        app.world_mut().spawn(PrimaryWindow);
        app.update();
        assert_eq!(receiver.try_recv().unwrap()["status"], "scene_unavailable");
        assert_eq!(app.world().resource::<Messages<KeyboardInput>>().len(), 1);

        let (reply, mut receiver) = tokio::sync::oneshot::channel();
        let mut app = query_app(vec![
            KeyMsg::Type("ab".into()),
            KeyMsg::ReadChatSources(reply),
        ]);
        app.world_mut().spawn(PrimaryWindow);
        for _ in 0..2 {
            app.update();
            assert!(matches!(
                receiver.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            ));
        }
        app.update();
        assert_eq!(receiver.try_recv().unwrap()["status"], "scene_unavailable");
    }

    #[tokio::test]
    async fn chat_query_wait_is_bounded_without_a_running_app() {
        let queue = Arc::new(Mutex::new(Vec::new()));
        let response = queued_chat_sources_response(&queue, std::time::Duration::ZERO).await;
        assert_eq!(response["status"], "timeout");
        assert!(response["source"].is_null());
        assert!(response["self_chat_sources"].is_null());
        let mut queued = queue.lock().unwrap();
        let KeyMsg::ReadChatSources(reply) = queued.pop().unwrap() else {
            panic!("queued read request")
        };
        assert!(reply.is_closed());
    }

    #[test]
    fn resize_requires_a_single_bounded_integer_pair() {
        for (line, size) in [
            (r#"{"resize":[960,600]}"#, UVec2::new(960, 600)),
            (r#"{"resize":[1280,720]}"#, UVec2::new(1280, 720)),
            (r#"{"resize":[1,4096]}"#, UVec2::new(1, 4096)),
            (r#"{"resize":[4096,1]}"#, UVec2::new(4096, 1)),
        ] {
            assert!(
                matches!(KeyMsg::from_json_line(line), Some(KeyMsg::Resize(value)) if value == size)
            );
        }
        for line in [
            r#"{"resize":[0,600]}"#,
            r#"{"resize":[960,0]}"#,
            r#"{"resize":[-1,600]}"#,
            r#"{"resize":[960,-1]}"#,
            r#"{"resize":[4097,600]}"#,
            r#"{"resize":[960,4097]}"#,
            r#"{"resize":[960.0,600]}"#,
            r#"{"resize":[960,600.5]}"#,
            r#"{"resize":[1e100,600]}"#,
            r#"{"resize":[NaN,600]}"#,
            r#"{"resize":[18446744073709551616,600]}"#,
            r#"{"resize":[960]}"#,
            r#"{"resize":[960,600,1]}"#,
            r#"{"resize":"960x600"}"#,
            r#"{"resize":{"width":960,"height":600}}"#,
            r#"{"resize":null}"#,
            r#"{"resize":[true,600]}"#,
            r#"{"resize":["960",600]}"#,
            r#"{"resize":[960,600],"key":"Enter"}"#,
            r#"{"resize":[960,600],"screenshot":"frame.png"}"#,
            r#"{"resize":[960,600],"close":true}"#,
            r#"{"resize":[960,600],"query":"knobs"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
        assert!(knob_query_reply(r#"{"resize":[960,600],"query":"knobs"}"#, None).is_none());
    }

    #[test]
    fn resize_updates_only_primary_logical_resolution() {
        let mut app = app(vec![KeyMsg::Resize(UVec2::new(960, 600))], true);
        let mut window = Window::default();
        window.resolution.set_scale_factor_override(Some(2.0));
        let primary = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(primary).insert(window);
        let secondary = app.world_mut().spawn(Window::default()).id();
        let secondary_size = app
            .world()
            .get::<Window>(secondary)
            .unwrap()
            .resolution
            .size();
        app.update();
        let resolution = &app.world().get::<Window>(primary).unwrap().resolution;
        assert_eq!(resolution.size(), Vec2::new(960.0, 600.0));
        assert_eq!(resolution.physical_size(), UVec2::new(1920, 1200));
        assert_eq!(
            app.world()
                .get::<Window>(secondary)
                .unwrap()
                .resolution
                .size(),
            secondary_size
        );
        assert!(app.world().resource::<Messages<KeyboardInput>>().is_empty());
        assert!(app
            .world()
            .resource::<Messages<ScreenshotRequest>>()
            .is_empty());
        assert!(app
            .world()
            .resource::<Messages<WindowCloseRequested>>()
            .is_empty());
    }

    #[test]
    fn resize_without_window_is_safe_and_waits_for_primary_entity() {
        let mut app = app(vec![KeyMsg::Resize(UVec2::new(960, 600))], false);
        app.update();
        assert!(app
            .world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .is_empty());
        let primary = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(primary).despawn();
        app.world()
            .resource::<KeyDriveQueue>()
            .0
            .lock()
            .unwrap()
            .push(KeyMsg::Resize(UVec2::new(1280, 720)));
        app.update();
        assert_eq!(
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .len(),
            1
        );
        let primary = app
            .world_mut()
            .spawn((PrimaryWindow, Window::default()))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<Window>(primary)
                .unwrap()
                .resolution
                .size(),
            Vec2::new(1280.0, 720.0)
        );
    }

    #[test]
    fn resize_waits_for_preceding_text_and_preserves_later_keyboard_delivery() {
        let mut app = app(
            vec![
                KeyMsg::Type("ab".into()),
                KeyMsg::Resize(UVec2::new(960, 600)),
                KeyMsg::Press("enter".into()),
            ],
            false,
        );
        let primary = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(primary)
            .insert(Window::default());
        for _ in 0..2 {
            app.update();
            assert_ne!(
                app.world()
                    .get::<Window>(primary)
                    .unwrap()
                    .resolution
                    .size(),
                Vec2::new(960.0, 600.0)
            );
        }
        app.update();
        assert_eq!(
            app.world()
                .get::<Window>(primary)
                .unwrap()
                .resolution
                .size(),
            Vec2::new(960.0, 600.0)
        );
        let messages = app.world().resource::<Messages<KeyboardInput>>();
        let mut cursor = messages.get_cursor();
        assert!(cursor
            .read(messages)
            .any(|event| event.key_code == KeyCode::Enter && event.state == ButtonState::Pressed));
    }

    #[test]
    fn host_control_protocol_is_explicit_and_rejects_invalid_requests() {
        assert!(
            matches!(KeyMsg::from_json_line(r#"{"screenshot":"/tmp/frame.png"}"#), Some(KeyMsg::Screenshot(path)) if path == *"/tmp/frame.png")
        );
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"close":true}"#),
            Some(KeyMsg::Close)
        ));
        assert!(
            matches!(KeyMsg::from_json_line(r#"{"echo":"n1 a"}"#), Some(KeyMsg::Echo(text)) if text == "n1 a")
        );
        for line in [
            r#"{"echo":""}"#,
            r#"{"echo":7}"#,
            r#"{"echo":"a","close":true}"#,
            r#"{"screenshot":""}"#,
            r#"{"screenshot":true}"#,
            r#"{"screenshot":"x\u0000y"}"#,
            r#"{"close":false}"#,
            r#"{"close":"true"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"key":"Enter"}"#),
            Some(KeyMsg::Tap(_))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"text":"abc"}"#),
            Some(KeyMsg::Type(_))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"cursor":[2,3]}"#),
            Some(KeyMsg::Cursor(_))
        ));
    }

    fn app(messages: Vec<KeyMsg>, controls: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<KeyboardInput>()
            .insert_resource(KeyDriveQueue(Arc::new(Mutex::new(messages))))
            .add_plugins(KeyDrivePlugin::default());
        app.world_mut().spawn(PrimaryWindow);
        if controls {
            app.add_message::<ScreenshotRequest>()
                .add_message::<WindowCloseRequested>();
        }
        app
    }

    #[test]
    fn capture_and_close_wait_for_preceding_text_to_be_delivered() {
        let mut app = app(
            vec![
                KeyMsg::Type("ab".into()),
                KeyMsg::Screenshot("frame.png".into()),
                KeyMsg::Close,
            ],
            true,
        );
        for _ in 0..2 {
            app.update();
            assert!(app
                .world()
                .resource::<Messages<ScreenshotRequest>>()
                .is_empty());
            assert!(app
                .world()
                .resource::<Messages<WindowCloseRequested>>()
                .is_empty());
        }
        app.update();
        let captures = app.world().resource::<Messages<ScreenshotRequest>>();
        let mut cursor = captures.get_cursor();
        let requests: Vec<_> = cursor.read(captures).collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].path, PathBuf::from("frame.png"));
        assert_eq!(
            requests[0].feedback,
            super::super::screenshot::ScreenshotFeedback::Quiet
        );
        assert_eq!(
            app.world()
                .resource::<Messages<WindowCloseRequested>>()
                .len(),
            1
        );
    }

    #[test]
    fn absent_host_control_channels_preserve_keyboard_delivery() {
        let mut app = app(
            vec![
                KeyMsg::Screenshot("frame.png".into()),
                KeyMsg::Close,
                KeyMsg::Press("enter".into()),
            ],
            false,
        );
        app.update();
        let events = app.world().resource::<Messages<KeyboardInput>>();
        let mut cursor = events.get_cursor();
        let keys: Vec<_> = cursor.read(events).collect();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].key_code, KeyCode::Enter);
    }

    #[test]
    fn normal_primary_window_close_is_available_in_launcher_and_game() {
        for phase in [AppPhase::Launcher, AppPhase::InGame] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, WindowPlugin::default(), StatesPlugin))
                .init_state::<AppPhase>()
                .add_message::<KeyboardInput>()
                .add_plugins(KeyDrivePlugin::default());
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(phase);
            app.update();
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .push(KeyMsg::Close);
            app.update();
            assert_eq!(
                app.world_mut()
                    .query_filtered::<Entity, With<bevy::window::ClosingWindow>>()
                    .iter(app.world())
                    .count(),
                1,
            );
            assert_eq!(
                app.world()
                    .resource::<Messages<WindowCloseRequested>>()
                    .len(),
                1
            );
            app.update();
            assert_eq!(
                app.world_mut()
                    .query_filtered::<Entity, With<PrimaryWindow>>()
                    .iter(app.world())
                    .count(),
                0
            );
            assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
        }
    }
}

#[cfg(test)]
mod text_widget_tests;

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    #[test]
    fn plugin_omission_preserves_physical_input_without_a_queue() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin));
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyW,
            logical_key: Key::Character("w".into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW));
        assert!(!app.world().contains_resource::<KeyDriveQueue>());
        assert!(!app.world().contains_resource::<KeyDriveListener>());
    }

    #[test]
    fn no_listener_or_missing_runtime_keeps_queue_queries_available() {
        for plugin in [
            KeyDrivePlugin::default(),
            KeyDrivePlugin::listening_on("127.0.0.1:0".parse().unwrap()),
        ] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, plugin));
            let (reply, mut receive) = tokio::sync::oneshot::channel();
            app.world()
                .resource::<KeyDriveQueue>()
                .0
                .lock()
                .unwrap()
                .push(KeyMsg::ReadWorldInput(reply));
            app.update();
            assert!(receive.try_recv().is_ok());
            assert!(app.world().resource::<KeyDriveListener>().task.is_none());
        }
    }

    #[test]
    #[should_panic(expected = "was already added")]
    fn duplicate_plugin_owner_is_rejected() {
        App::new().add_plugins((KeyDrivePlugin::default(), KeyDrivePlugin::default()));
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "Dedicated synchronous test thread polls listener readiness; no frame or task worker is blocked."
    )]
    fn connect(addr: SocketAddr) -> TcpStream {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(50)) {
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                return stream;
            }
            assert!(
                Instant::now() < deadline,
                "Listener did not become available"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "Dedicated test thread waits for socket requests to reach the queue."
    )]
    fn legacy_hold_survives_separate_peer_connections() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = port.local_addr().unwrap();
        drop(port);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .insert_resource(super::super::launcher_ui::RuntimeHandle(
                runtime.handle().clone(),
            ))
            .add_plugins(KeyDrivePlugin::listening_on(addr));
        app.world_mut().spawn(PrimaryWindow);
        app.update();
        let queue = app.world().resource::<KeyDriveQueue>().0.clone();
        for (request, expected) in [
            (b"{\"key\":\"w\",\"down\":true}\n".as_slice(), true),
            (b"{\"key\":\"w\",\"up\":true}\n".as_slice(), false),
        ] {
            let mut peer = connect(addr);
            peer.write_all(request).unwrap();
            drop(peer);
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if queue
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|msg| matches!(msg, KeyMsg::Injection(Request::PeerReset)))
                {
                    break;
                }
                assert!(Instant::now() < deadline, "peer EOF was not queued");
                std::thread::sleep(Duration::from_millis(5));
            }
            app.update();
            assert_eq!(
                app.world()
                    .resource::<ButtonInput<KeyCode>>()
                    .pressed(KeyCode::KeyW),
                expected
            );
        }
    }

    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "Dedicated synchronous test thread polls socket cleanup; no frame or task worker is blocked."
    )]
    fn listener_and_connected_peer_stop_on_exit_and_app_drop() {
        for exit_message in [true, false] {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let (unrelated_reply, unrelated_wait) = tokio::sync::oneshot::channel();
            let unrelated = runtime.spawn(async { unrelated_wait.await.unwrap() });
            let port = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = port.local_addr().unwrap();
            drop(port);
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
                .insert_resource(super::super::launcher_ui::RuntimeHandle(
                    runtime.handle().clone(),
                ))
                .add_plugins(KeyDrivePlugin::listening_on(addr));
            app.update();
            let queue = app.world().resource::<KeyDriveQueue>().0.clone();
            let mut peer = connect(addr);
            peer.write_all(b"{\"query\":\"knobs\"}\n").unwrap();
            let mut response = String::new();
            BufReader::new(&mut peer).read_line(&mut response).unwrap();
            assert!(!response.is_empty());
            peer.write_all(b"{\"key\":").unwrap();
            if exit_message {
                queue.lock().unwrap().push(KeyMsg::Press("w".into()));
                app.world_mut().write_message(AppExit::Success);
                app.update();
                assert!(app.world().resource::<KeyDriveListener>().task.is_none());
                assert!(queue.lock().unwrap().is_empty());
            }
            drop(app);
            let mut byte = [0];
            match peer.read(&mut byte) {
                Ok(0) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                    ) => {}
                result => panic!("Connected peer survived listener shutdown: {result:?}"),
            }
            drop(peer);
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                if TcpListener::bind(addr).is_ok() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "Listener port remained bound after cleanup"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            unrelated_reply.send(42).unwrap();
            assert_eq!(runtime.block_on(unrelated).unwrap(), 42);
        }
    }
}
