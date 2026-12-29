mod screen_edge;
pub use screen_edge::ScreenEdgePanning;

use bevy::ecs::message::MessageCursor;
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseWheel};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowEvent};

use crate::camera::{yaw_for_heading, CameraMode, ChaseCamera, ViewFov, WheelZoom};
pub use kuluu_render_core::pointer_state::{DragTrack, MousePointer};
use kuluu_render_core::schedule_sets::PointerSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

// The chase-camera aim laws, single-sourced here so keyboard, gamepad and mouse
// can never drift onto separate scales. Retail authors both per 1/60 s frame tick
// (`UpdatePlayerFollowingCamera`, FFXiMain.dll retail-2026-09 RVA 0x1EE60), so
// every coefficient below carries the x60 into seconds.

/// Azimuth a fully-deflected orbit axis sweeps, at retail's nominal rig radius
/// (FFXiMain.dll retail-2026-09 .rdata RVA 0x32A3EC per frame tick).
pub const CAMERA_ORBIT_RATE_RAD_PER_SEC: f32 = 0.027_924_445 * 60.0;

/// The radius the orbit normalises against, i.e. where `CAMERA_ORBIT_RATE_RAD_PER_SEC`
/// applies whole (FFXiMain.dll retail-2026-09 .rdata RVA 0x32A3E8).
pub const CAMERA_ORBIT_NOMINAL_RADIUS_YALMS: f32 = 6.0;

/// Divisor guard on that normalisation (FFXiMain.dll retail-2026-09 .rdata RVA
/// 0x329A18).
pub const CAMERA_AIM_MIN_DISTANCE_YALMS: f32 = 0.01;

/// Whether the followed actor currently lets the rig orbit freely, which decides whether the
/// orbit law normalises against radius at all. Addresses below are `FFXiMain.dll retail-2026-09`.
/// Retail reads one actor byte through a vtable slot: getter `vt+0x330` = RVA 0xA4670, and the two
/// non-skeleton classes sharing that slot return constant 1. The orbit site tests it as a boolean, so
/// the scaling block behind it is jumped over whenever the byte is non-zero — `call [eax + 0x330]`
/// (0x1F036), `test al,al` (0x1F03C), `jne 0x1f0a2` (0x1F03E) over a block that floors the
/// eye-to-lookat distance at `.rdata 0x329A18` and divides `.rdata 0x32A3E8` by it. The constructor
/// initialises the byte to 1 (0xA8A1C), so a plain retail actor free-runs and orbits at a flat angular
/// rate; only authored motion writing zero into that channel turns radius normalisation on. kuluu does
/// not parse that channel yet, so every caller passes this default; the settling read is the
/// joint-curve writer storing `round(curve x .rdata 0x329A20) & 0xff` into the byte (0x4BCE3/0x4BCF8).
pub const FOLLOW_ACTOR_FREE_RUN_DEFAULT: bool = true;

/// World-space eye rise a fully-deflected height axis produces; the law adds to the
/// eye's world Y and leaves the XZ offset alone (FFXiMain.dll retail-2026-09 .rdata
/// RVA 0x32A3E4 per frame tick).
pub const CAMERA_EYE_RISE_YALMS_PER_SEC: f32 = 0.106_666_67 * 60.0;

/// Azimuth rate of `axis` under the orbit law. A free-running actor (`free_run`, see
/// [`FOLLOW_ACTOR_FREE_RUN_DEFAULT`]) turns at a flat angular rate whatever the radius; only an
/// actor whose authored channel cleared that byte keeps constant tangential speed, so a closer rig
/// turns faster. Pass None as `eye_to_lookat_yalms` when the mode has no following-camera radius,
/// which leaves the normalisation inert regardless of `free_run`.
pub fn camera_orbit_yaw_rate_rad_per_sec(
    axis: f32,
    free_run: bool,
    eye_to_lookat_yalms: Option<f32>,
) -> f32 {
    let normalise = |distance: f32| {
        CAMERA_ORBIT_RATE_RAD_PER_SEC
            * (CAMERA_ORBIT_NOMINAL_RADIUS_YALMS / distance.max(CAMERA_AIM_MIN_DISTANCE_YALMS))
    };
    match (free_run, eye_to_lookat_yalms) {
        (false, Some(distance)) => axis * normalise(distance),
        _ => axis * CAMERA_ORBIT_RATE_RAD_PER_SEC,
    }
}

/// Pitch rate that reproduces retail's eye-Y rise inside a polar rig: at radius r
/// and elevation p the same world-space rise is `rise x cos(p) / r`. Pass None as
/// `eye_to_lookat_yalms` when the mode has no following-camera radius.
pub fn camera_height_pitch_rate_rad_per_sec(
    axis: f32,
    pitch_radians: f32,
    eye_to_lookat_yalms: Option<f32>,
) -> f32 {
    let rate = |distance: f32| {
        CAMERA_EYE_RISE_YALMS_PER_SEC * pitch_radians.cos()
            / distance.max(CAMERA_AIM_MIN_DISTANCE_YALMS)
    };
    axis * eye_to_lookat_yalms.map_or(
        CAMERA_EYE_RISE_YALMS_PER_SEC * pitch_radians.cos() / CAMERA_ORBIT_NOMINAL_RADIUS_YALMS,
        rate,
    )
}

/// Same screen-space convention as `mouse_aim_axis`; kuluu drives aim from this while a drag is
/// engaged, and from `mouse_aim_axis` otherwise (see the mode note there).
pub fn mouse_drag_aim_axis(
    cursor: Vec2,
    anchor: Vec2,
    window_size: Vec2,
    saturation_fraction: f32,
) -> Vec2 {
    let span = window_size * saturation_fraction;
    if span.x <= 0.0 || span.y <= 0.0 {
        return Vec2::ZERO;
    }
    let offset = Vec2::new(cursor.x - anchor.x, anchor.y - cursor.y) / span;
    offset.clamp(Vec2::NEG_ONE, Vec2::ONE)
}

/// Retail aims from the cursor's absolute position, never its motion: the
/// normalized-offset accessors of the mouse input object take the cursor
/// against a screen rect and saturate toward ±1.0 at the edges (X `0x125FE0`,
/// Y `0x126100`; FFXiMain.dll retail-2026-09), and that handler emits virtual
/// arrow presses (dispatcher seed 0x125360, actions 0x16..0x19) which the same
/// integration as the real arrows consumes — no per-pixel radian sensitivity
/// exists on this path. Returns the saturated `(yaw+, pitch-up+)` aim axis from
/// `cursor`, a top-left-origin y-down window-relative position in logical pixels
/// like `CursorMoved::position`, against the same-unit `window_size`; degenerate
/// sizes return ZERO.
/// Which of those two accessors retail uses is decided by the mouse state byte of
/// `FFXiMain.dll retail-2026-09` (`[obj+0x4D]`, recorded as M36):
/// while it reads 5 or 4 the axis dispatcher takes the *anchor-relative* pair (RVA 0x126190 / 0x126200,
/// saturating at `.rdata` RVA 0x32A39C = 0.2 and 0x32DF9C = 1/21 of the extent), otherwise it returns
/// the stored absolute samples (`[obj+0x8C]` / `[obj+0x90]`, normalised by half the screen rect, which is
/// what this function computes; their writer is RVA 0x157720).
pub fn mouse_aim_axis(cursor: Vec2, window_size: Vec2) -> Vec2 {
    let half = 0.5 * window_size;
    if half.x <= 0.0 || half.y <= 0.0 {
        return Vec2::ZERO;
    }
    let offset = Vec2::new((cursor - half).x, (half - cursor).y) / half;
    offset.clamp(Vec2::NEG_ONE, Vec2::ONE)
}

/// Retail (`FFXiMain.dll retail-2026-09`) enters aim-drag through one of two arms, both measured per
/// button slot. The first is
/// displacement from the press anchor (`[obj + slot*8 + 0x1C/+0x20]`): squared cursor offset must
/// exceed `0x40`, i.e. more than eight pixels — `imul / imul / add; cmp edx, 0x40 / jg` at RVA
/// 0x125251 (right-button chain) and RVA 0x125111 (left-button chain).
const DRAG_ENGAGE_PX_SQ: f32 = 64.0;

/// The second arm (`FFXiMain.dll retail-2026-09`), for a button held down without travelling: each
/// slot carries a countdown armed to
/// `0x41c80000` = 25.0 (`[obj+0x78]` right at RVA 0x1252A6, `[obj+0x74]` left at RVA 0x1250CD and
/// 0x125063), the whole-tick clock is subtracted from it while the button is down (RVA
/// 0x1251FE..0x125216, 0x1250B0..0x1250C8) and entry is admitted once `fcomp 0.0` reports not-above
/// (`fld / fcomp dword [0x103295d8] / fnstsw ax / test ah, 0x41 / jp` at RVA 0x125256 and 0x125116).
/// That clock is the M29 tick — 1/60 s, two units per frame at the default cap — so 25 of them is
/// ~0.42 s of real time whatever the frame rate.
const DRAG_ENGAGE_HOLD_SECS: f32 = 25.0 / 60.0;

/// While dragging, retail's aim axes (`FFXiMain.dll retail-2026-09`) are not the cursor against the
/// screen centre but the cursor measured from the anchor it stores at `+0x38/+0x3C`, over a fifth of the extent and then
/// clamped to ±1 (`.rdata` RVA 0x32A39C = 0.2; accessors RVA 0x126190 / 0x126200, which the axis
/// dispatcher takes only while the mode byte reads 5 — see `mouse_drag_aim_axis`).
pub const DRAG_SATURATION_FRACTION: f32 = 0.2;

/// The left-button chain's saturation is a twenty-first of the extent instead (`FFXiMain.dll
/// retail-2026-09 .rdata` RVA 0x32DF9C
/// = `3d430c31` = 0.0476185), so it saturates almost three times sooner than the right one does.
pub const LEFT_DRAG_SATURATION_FRACTION: f32 = 1.0 / 21.0;

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CursorLockRequest {
    pub locked: bool,
}

/// The Config > Mouse/Cam. Mouse Control choice: where a walk drag and a camera drag measure
/// from. Both types walk only while the walk button holds and stop on release.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseControl {
    /// From the press point: the drag's own displacement steers.
    #[default]
    Type1,
    /// From the window centre, wherever the press began. The camera drag's centre is recorded in
    /// docs/mouse-cam-type2-drag-origin-observations-implement-d433-w66-20261225.json.
    Type2,
}

/// Which buttons turn the camera and which walks, from the effective Config > Misc. 2 > Keyboard
/// Size (docs/mouse-button-roles-keyboard-size-observations.md).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseButtonRoles {
    /// Compact 2: left and right drags turn the camera; a middle drag walks.
    #[default]
    MiddleWalks,
    /// Full and Compact 1: a left drag walks, a right drag turns the camera, and a middle release
    /// opens the main menu.
    LeftWalks,
}

impl MouseButtonRoles {
    /// Whether a left drag aims the camera in `mode`. First person keeps the left-drag aim in both
    /// states; the reference trials did not cover it.
    pub fn left_aims(self, mode: CameraMode) -> bool {
        self == Self::MiddleWalks || mode == CameraMode::FirstPerson
    }
}

/// The walk a third-person walk drag asks for this frame, as virtual movement presses: x is
/// camera-right (+1) or camera-left (-1), y is forward (+1) or backward (-1). Zero when no drag
/// walks. The movement dispatcher reads it like a stick fully deflected on each pressed axis.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct PointerWalk(pub Vec2);

/// The walk presses for a cursor at `cursor` measured from `reference`, in a `window` of that size,
/// all in logical pixels with y down. An axis presses once the cursor is more than
/// [`LEFT_DRAG_SATURATION_FRACTION`] of the window's extent from the reference along it: the
/// reference started walking at 61 px horizontally and 35 px vertically on a 1280x720 window, and not at
/// 60 and 34; the threshold is a window fraction, so it scales with the window.
pub fn pointer_walk_axes(cursor: Vec2, reference: Vec2, window: Vec2) -> Vec2 {
    let threshold = window * LEFT_DRAG_SATURATION_FRACTION;
    let offset = Vec2::new(cursor.x - reference.x, reference.y - cursor.y);
    let press = |offset: f32, threshold: f32| {
        if threshold > 0.0 && offset.abs() > threshold {
            offset.signum()
        } else {
            0.0
        }
    };
    Vec2::new(press(offset.x, threshold.x), press(offset.y, threshold.y))
}

/// Publishes [`PointerWalk`] from the walk button of [`MouseButtonRoles`] in third person: an
/// engaged left drag, or a held middle button, which walks from the press with no engagement wait.
/// Holding the right button too walks nowhere, as in the reference. First person keeps its
/// left-drag aim instead, and a drag the minimap pan owns does not walk.
pub fn pointer_walk_system(
    pointer: Res<MousePointer>,
    input_mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    control: Option<Res<MouseControl>>,
    roles: Option<Res<MouseButtonRoles>>,
    #[cfg(not(target_arch = "wasm32"))] minimap_drag: Option<
        Res<kuluu_render_core::pointer_state::MinimapDrag>,
    >,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut walk: ResMut<PointerWalk>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let minimap_panning = minimap_drag.as_deref().is_some_and(|drag| drag.active());
    #[cfg(target_arch = "wasm32")]
    let minimap_panning = false;
    let walking = match roles.as_deref().copied().unwrap_or_default() {
        MouseButtonRoles::LeftWalks => {
            (pointer.left && pointer.left_dragged).then_some(&pointer.left_track)
        }
        MouseButtonRoles::MiddleWalks => {
            (pointer.middle && !pointer.left).then_some(&pointer.middle_track)
        }
    };
    let axes = match (pointer.cursor_pos, windows.single(), walking) {
        (Some(cursor), Ok(window), Some(track))
            if !pointer.right
                && !minimap_panning
                && matches!(*input_mode, InputMode::World)
                && *camera_mode == CameraMode::Chase =>
        {
            let reference = match control.as_deref().copied().unwrap_or_default() {
                MouseControl::Type1 => track.press_pos,
                MouseControl::Type2 => Some(window.size() * 0.5),
            };
            reference.map_or(Vec2::ZERO, |reference| {
                pointer_walk_axes(cursor, reference, window.size())
            })
        }
        _ => Vec2::ZERO,
    };
    if walk.0 != axes {
        walk.0 = axes;
    }
}

pub struct MousePlugin;

impl Plugin for MousePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MousePointer>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<CameraMode>()
            .init_resource::<ChaseCamera>()
            // A host adding only this plugin gets both resources its systems use.
            .init_resource::<ViewFov>()
            .init_resource::<WheelZoom>()
            .init_resource::<PointerWalk>()
            .init_resource::<MouseButtonRoles>()
            .configure_sets(PreUpdate, PointerSet::WheelZoom.after(PointerSet::Collect))
            .add_systems(
                PreUpdate,
                (
                    collect_mouse_system.in_set(PointerSet::Collect),
                    pointer_walk_system,
                )
                    .chain()
                    .after(bevy::input::InputSystems),
            )
            // Retail's wheel never moves the focal itself. The message handler only adds frames
            // owed (RVA 0x25E210); a frame function drains one per frame (RVA 0x25E240 through thunk
            // RVA 0x25E0E0); and the camera update spends whatever is owed, keys first. In kuluu
            // `dispatch_movement_system` is that consumer, so these two systems only keep the
            // counter honest (`FFXiMain.dll retail-2026-09`, M34).
            .add_systems(
                PreUpdate,
                wheel_zoom_accumulate_system.in_set(PointerSet::WheelZoom),
            )
            .add_systems(FixedPostUpdate, wheel_zoom_drain_system)
            .add_systems(
                Update,
                mouse_camera_system
                    .in_set(PointerSet::Camera)
                    .run_if(crate::cutscene::player_camera_allowed),
            );
    }
}

/// Retail's two engagement arms for one button slot, run every frame while that button is held. Both
/// arms come from the mouse state machine (M36): squared displacement from the press anchor, or expiry
/// of the hold countdown.
fn update_drag_engagement(
    held: bool,
    dragged: &mut bool,
    track: &mut DragTrack,
    cursor: Option<Vec2>,
    frame_motion: Vec2,
    delta_secs: f32,
) {
    if !held {
        // Retail's release path stores mode 0 and re-arms the countdown; neither survives a release.
        *dragged = false;
        *track = DragTrack::default();
        return;
    }
    let disp = if let (Some(anchor), Some(cursor)) = (track.press_pos, cursor) {
        cursor - anchor
    } else {
        // No anchor to measure against yet: integrate what this frame reported instead, and adopt the
        // first real sample as the anchor for later frames.
        track.travel_since_press += frame_motion;
        if track.press_pos.is_none() {
            track.press_pos = cursor;
        }
        track.travel_since_press
    };
    if disp.length_squared() > DRAG_ENGAGE_PX_SQ {
        *dragged = true;
        return;
    }
    if !*dragged {
        track.held_secs += delta_secs;
        if track.held_secs >= DRAG_ENGAGE_HOLD_SECS {
            *dragged = true;
        }
    }
}

/// A release is a click when the button was held and its press never engaged a drag.
pub fn is_click_release(held: bool, dragged: bool) -> bool {
    held && !dragged
}

fn apply_mouse_button(pointer: &mut MousePointer, event: &MouseButtonInput) {
    let pressed = event.state == ButtonState::Pressed;
    match event.button {
        MouseButton::Left => {
            if pressed {
                pointer.left_dragged = false;
                pointer.left_track = DragTrack {
                    press_pos: pointer.cursor_pos,
                    ..default()
                };
                pointer.delta = Vec2::ZERO;
            } else {
                pointer.left_released_after_drag |= pointer.left_dragged;
            }
            pointer.left = pressed;
        }
        MouseButton::Right => {
            if pressed {
                pointer.right_dragged = false;
                pointer.right_track = DragTrack {
                    press_pos: pointer.cursor_pos,
                    ..default()
                };
                pointer.delta = Vec2::ZERO;
            } else {
                pointer.right_clicked |= is_click_release(pointer.right, pointer.right_dragged);
            }
            pointer.right = pressed;
        }
        MouseButton::Middle => {
            if pressed {
                pointer.middle_dragged = false;
                pointer.middle_track = DragTrack {
                    press_pos: pointer.cursor_pos,
                    ..default()
                };
            } else {
                pointer.middle_released |= pointer.middle;
            }
            pointer.middle = pressed;
        }
        _ => {}
    }
}

/// Window events preserve cursor/button order, unlike the separate typed queues.
/// Return per-button motion still owed to this frame's held-gesture sample.
fn collect_window_mouse(
    events: &Messages<WindowEvent>,
    reader: &mut MessageCursor<WindowEvent>,
    pointer: &mut MousePointer,
    locked: bool,
) -> Option<[Vec2; 3]> {
    let mut used = false;
    let mut motion = [Vec2::ZERO; 3];
    for event in reader.read(events) {
        match event {
            WindowEvent::MouseMotion(event) => {
                used = true;
                tracing::trace!(target: "input_trace", delta = ?event.delta, "Raw mouse motion");
                pointer.delta += event.delta;
                if pointer.left {
                    motion[0] += event.delta;
                }
                if pointer.right {
                    motion[1] += event.delta;
                }
                if pointer.middle {
                    motion[2] += event.delta;
                }
                if locked && (pointer.left || pointer.right) {
                    if let Some(position) = pointer.cursor_pos.as_mut() {
                        *position += event.delta;
                    }
                }
            }
            WindowEvent::CursorMoved(event) => {
                used = true;
                tracing::trace!(target: "input_trace", position = ?event.position, locked, "Logical cursor position");
                if !locked || !(pointer.left || pointer.right) {
                    pointer.cursor_pos = Some(event.position);
                }
            }
            WindowEvent::MouseWheel(event) => {
                used = true;
                tracing::trace!(target: "input_trace", unit = ?event.unit, y = event.y, "Mouse wheel input");
                pointer.wheel += event.y;
            }
            WindowEvent::MouseButtonInput(event) => {
                used = true;
                let slot = match event.button {
                    MouseButton::Left => Some(0),
                    MouseButton::Right => Some(1),
                    MouseButton::Middle => Some(2),
                    _ => None,
                };
                if let Some(slot) = slot {
                    if event.state == ButtonState::Released {
                        // Sample at release, before later cursor events can change its position.
                        let (held, dragged, track) = match slot {
                            0 => (
                                pointer.left,
                                &mut pointer.left_dragged,
                                &mut pointer.left_track,
                            ),
                            1 => (
                                pointer.right,
                                &mut pointer.right_dragged,
                                &mut pointer.right_track,
                            ),
                            _ => (
                                pointer.middle,
                                &mut pointer.middle_dragged,
                                &mut pointer.middle_track,
                            ),
                        };
                        update_drag_engagement(
                            held,
                            dragged,
                            track,
                            pointer.cursor_pos,
                            motion[slot],
                            0.0,
                        );
                    }
                    motion[slot] = Vec2::ZERO;
                }
                apply_mouse_button(pointer, event);
            }
            _ => {}
        }
    }
    used.then_some(motion)
}

pub fn collect_mouse_system(
    mode: Res<InputMode>,
    time: Res<Time>,
    mut motion: MessageReader<MouseMotion>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut wheel: MessageReader<MouseWheel>,
    mut cursor: MessageReader<CursorMoved>,
    windows: Query<(&Window, &CursorOptions), With<PrimaryWindow>>,
    mut state: ResMut<MousePointer>,
    mut was_focused: Local<Option<bool>>,
    window_events: Option<Res<Messages<WindowEvent>>>,
    mut window_cursor: Local<MessageCursor<WindowEvent>>,
    roles: Option<Res<MouseButtonRoles>>,
    mut was_roles: Local<Option<MouseButtonRoles>>,
) {
    // A release outside the window may never arrive. Cancel the gesture when focus goes, before any
    // consumer runs. A resting pointer keeps its position for screen-edge panning; a held gesture's
    // is dropped, since a locked drag moves it off the window. Input after that still counts: a
    // press on the window focuses it again, and the key drive injects pointer input without focus.
    let focused = windows.single().map_or(true, |(window, _)| window.focused);
    if was_focused.replace(focused) == Some(true) && !focused {
        motion.clear();
        buttons.clear();
        wheel.clear();
        cursor.clear();
        if let Some(events) = window_events.as_deref() {
            window_cursor.clear(events);
        }
        let held = state.left || state.right || state.middle;
        *state = MousePointer {
            cursor_pos: state.cursor_pos.filter(|_| !held),
            ..default()
        };
        return;
    }

    // A role change under a held button was not observed in the reference; cancel the gesture.
    let roles = roles.as_deref().copied().unwrap_or_default();
    if was_roles.replace(roles).is_some_and(|was| was != roles)
        && (state.left || state.right || state.middle)
    {
        *state = MousePointer {
            cursor_pos: state.cursor_pos,
            ..default()
        };
    }

    state.delta = Vec2::ZERO;
    state.wheel = 0.0;
    state.left_released_after_drag = false;
    state.right_clicked = false;
    state.middle_released = false;

    let locked = windows.single().is_ok_and(|(window, options)| {
        window.focused && options.grab_mode == CursorGrabMode::Locked
    });

    let ordered_motion = window_events
        .as_deref()
        .and_then(|events| collect_window_mouse(events, &mut window_cursor, &mut state, locked));
    if ordered_motion.is_some() {
        // Winit and the key driver mirror these events into both queue forms.
        motion.clear();
        buttons.clear();
        wheel.clear();
        cursor.clear();
        if let Ok((window, options)) = windows.single() {
            tracing::trace!(target: "input_trace", scale = window.scale_factor(), focused = window.focused, grab_mode = ?options.grab_mode, "Mouse window state");
        }
    } else {
        // Callers publishing only typed messages retain frame batching.
        for ev in motion.read() {
            tracing::trace!(target: "input_trace", delta = ?ev.delta, "Raw mouse motion");
            state.delta += ev.delta;
        }
        let motion_delta = state.delta;
        if locked && (state.left || state.right) {
            for ev in cursor.read() {
                tracing::trace!(target: "input_trace", position = ?ev.position, locked, "Logical cursor position");
            }
            cursor.clear();
            if let Some(position) = state.cursor_pos.as_mut() {
                *position += motion_delta;
            }
        } else {
            for ev in cursor.read() {
                tracing::trace!(target: "input_trace", position = ?ev.position, locked, "Logical cursor position");
                state.cursor_pos = Some(ev.position);
            }
        }
        for ev in wheel.read() {
            tracing::trace!(target: "input_trace", unit = ?ev.unit, y = ev.y, "Mouse wheel input");
            state.wheel += ev.y;
        }
        if motion_delta != Vec2::ZERO || state.wheel != 0.0 {
            if let Ok((window, options)) = windows.single() {
                tracing::trace!(target: "input_trace", scale = window.scale_factor(), focused = window.focused, grab_mode = ?options.grab_mode, "Mouse window state");
            }
        }
        for event in buttons.read() {
            apply_mouse_button(&mut state, event);
        }
    }

    let delta_secs = time.delta_secs();
    // Field-wise borrows: one `ResMut` deref, then the two slots are independent.
    let pointer = &mut *state;
    // Read after the button pass on purpose: a press zeroes this frame's motion, and travel since
    // that press must not include what happened before it.
    let cursor_pos = pointer.cursor_pos;
    let frame_motion = ordered_motion.unwrap_or([pointer.delta; 3]);
    update_drag_engagement(
        pointer.left,
        &mut pointer.left_dragged,
        &mut pointer.left_track,
        cursor_pos,
        frame_motion[0],
        delta_secs,
    );
    update_drag_engagement(
        pointer.right,
        &mut pointer.right_dragged,
        &mut pointer.right_track,
        cursor_pos,
        frame_motion[1],
        delta_secs,
    );
    update_drag_engagement(
        pointer.middle,
        &mut pointer.middle_dragged,
        &mut pointer.middle_track,
        cursor_pos,
        frame_motion[2],
        delta_secs,
    );

    if !matches!(*mode, InputMode::World) {
        state.delta = Vec2::ZERO;
        state.wheel = 0.0;
    }
}

pub fn mouse_camera_system(
    pointer: Res<MousePointer>,
    camera_mode: Res<CameraMode>,
    input_mode: Res<InputMode>,
    state: Res<SceneState>,
    move_intent: Option<Res<kuluu_render_actors::combat_stance::SelfMoveIntent>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    time: Res<Time>,
    mut chase: ResMut<ChaseCamera>,
    axes: Option<Res<crate::camera::CameraAxes>>,

    edge_panning: Option<Res<ScreenEdgePanning>>,
    mut prev_drag: Local<bool>,
    mut first_anchor: Local<Option<Vec2>>,
    mut first_person_input: Option<ResMut<crate::first_person_aim::FirstPersonAimInput>>,
    roles: Option<Res<MouseButtonRoles>>,
    control: Option<Res<MouseControl>>,
) {
    let mode = *camera_mode;
    let roles = roles.as_deref().copied().unwrap_or_default();
    if let Some(input) = first_person_input.as_deref_mut() {
        input.pointer = Vec2::ZERO;
        input.edge = Vec2::ZERO;
    }
    // At Compact 2 a second press keeps the anchor of the button already held
    // (docs/charts/input-mouse-camera-drags.md, "Keyboard Size Compact 2 left drag").
    let first_press = if pointer.right {
        pointer.right_track.press_pos
    } else if pointer.left {
        pointer.left_track.press_pos
    } else {
        None
    };
    *first_anchor = (pointer.left || pointer.right)
        .then(|| first_anchor.or(first_press))
        .flatten();
    let shared_anchor = first_anchor.filter(|_| roles == MouseButtonRoles::MiddleWalks);
    // A held button does not start a drag. Drag aiming begins after engagement (mode byte 4 or 5)
    // and measures from the press anchor, or at Type 2 from the window centre. Which chain
    // wins when a frame engages both follows retail's mouse handler, which runs the right-button
    // chain first (`call 0x125170` at RVA 0x1253A6) and the left-button chain last (RVA 0x1253AD),
    // so the byte ends up reading 4: kuluu checks left first. Addresses are `FFXiMain.dll
    // retail-2026-09`. The minimap pan claims the same cursor by clearing `cursor_pos` on the
    // frames it owns. Where the left button walks ([`pointer_walk_system`]) it leaves the camera
    // alone. First person keeps its tighter left-drag saturation, which the reference trials did
    // not cover.
    let left_saturation = match mode {
        CameraMode::FirstPerson => LEFT_DRAG_SATURATION_FRACTION,
        CameraMode::Chase => DRAG_SATURATION_FRACTION,
    };
    // The pinned reference maps its Type 2 origin (-4, -15.5) px off the centre. That is a
    // reference-port defect (`bd recall reference-mouse-frame-metrics`), so it is not copied.
    let window_centre = (control.as_deref() == Some(&MouseControl::Type2))
        .then(|| windows.single().ok().map(|window| window.size() * 0.5))
        .flatten();
    let anchor_of = |press: Option<Vec2>| window_centre.or(shared_anchor).or(press);
    let drag = if pointer.left_dragged && roles.left_aims(mode) {
        Some((anchor_of(pointer.left_track.press_pos), left_saturation))
    } else if pointer.right_dragged {
        Some((
            anchor_of(pointer.right_track.press_pos),
            DRAG_SATURATION_FRACTION,
        ))
    } else {
        None
    };
    let drag_active = drag.is_some();
    let world_input = input_mode.at_base();
    if screen_edge::admits_mode(&input_mode) {
        let axes = axes.as_deref().copied().unwrap_or_default();
        // (anchor, cursor, axis, edge): drag keeps its axis signs; edge panning never
        // multiplies by them because the reference cancels the integrator inversion.
        let aim = pointer
            .cursor_pos
            .zip(windows.single().ok())
            .and_then(|(cursor, window)| {
                if let Some((Some(anchor), saturation)) = drag.filter(|_| world_input) {
                    Some((
                        anchor,
                        cursor,
                        mouse_drag_aim_axis(cursor, anchor, window.size(), saturation),
                        false,
                    ))
                // Reference observation
                // (docs/edge-pan-paired-observations-survey-5ef9-w57-20261203.json): the
                // reference pans on through focus loss, so this branch does not test focus.
                } else if state.snapshot.stage == kuluu_snapshot::Stage::InZone
                    && state.snapshot.self_char_id.is_some()
                    && !pointer.left
                    && !pointer.right
                    && !pointer.middle
                {
                    edge_panning.as_deref().and_then(|setting| {
                        let axis = setting.axis(cursor, window.size());
                        // First person pans only on the left and right edges.
                        let axis = if mode == CameraMode::FirstPerson {
                            Vec2::new(axis.x, 0.0)
                        } else {
                            axis
                        };
                        (axis != Vec2::ZERO).then_some((cursor, cursor, axis, true))
                    })
                } else {
                    None
                }
            });
        if let Some((anchor, cursor, input_axis, edge)) = aim {
            let axis = if edge {
                input_axis
            } else {
                input_axis
                    * match mode {
                        CameraMode::Chase => {
                            Vec2::new(axes.third_person_x.sign(), axes.third_person_y.sign())
                        }
                        CameraMode::FirstPerson => {
                            Vec2::new(axes.first_person_x.sign(), axes.first_person_y.sign())
                        }
                    }
            };
            if mode == CameraMode::FirstPerson && first_person_input.is_some() {
                let input = first_person_input.as_deref_mut().unwrap();
                if edge {
                    input.edge = axis;
                } else {
                    input.pointer = Vec2::new(-axis.x, axis.y);
                }
            } else {
                let rig = match mode {
                    CameraMode::Chase => Some(chase.orbit_radius()),
                    CameraMode::FirstPerson => None,
                };
                let yaw_before = chase.yaw;
                chase.yaw +=
                    camera_orbit_yaw_rate_rad_per_sec(axis.x, FOLLOW_ACTOR_FREE_RUN_DEFAULT, rig)
                        * time.delta_secs();
                if axis != Vec2::ZERO {
                    tracing::trace!(target: "input_trace", ?anchor, ?cursor, ?axis, yaw_delta = chase.yaw - yaw_before, delta_secs = time.delta_secs(), "Pointer camera aim");
                }

                // First-person edges leave pitch alone; the reference top and bottom edges
                // produce no axis there.
                if !(edge && mode == CameraMode::FirstPerson) {
                    let (lo, hi) = match mode {
                        CameraMode::Chase => (ChaseCamera::PITCH_MIN, ChaseCamera::PITCH_MAX),
                        CameraMode::FirstPerson => {
                            (ChaseCamera::FP_PITCH_MIN, ChaseCamera::FP_PITCH_MAX)
                        }
                    };
                    chase.pitch = (chase.pitch
                        + camera_height_pitch_rate_rad_per_sec(axis.y, chase.pitch, rig)
                            * time.delta_secs())
                    .clamp(lo, hi);
                }
            }
        }
    }

    // FP mouse-look is a temporary glance that snaps back to facing on
    // release — but only from a standstill. While moving, the pan steers the
    // heading (dispatch_movement_system commits chase.yaw as the run heading),
    // so snapping back to the lagged server heading would jerk the view.
    let moving = move_intent.is_some_and(|m| m.moving);
    if first_person_input.is_none()
        && matches!(mode, CameraMode::FirstPerson)
        && *prev_drag
        && !drag_active
        && !moving
    {
        chase.yaw = yaw_for_heading(state.snapshot.self_pos.heading);
        chase.pitch = 0.0;
    }
    *prev_drag = drag_active;
}

/// Retail's `WM_MOUSEWHEEL` handler, and all it does (`FFXiMain.dll retail-2026-09`: zDelta/120 at
/// RVA `0x1DD8`, adder RVA `0x25E210`). It moves no focal and consults no camera mode — the backlog
/// simply grows, and only the camera update spends it. Keeping this apart from `mouse_camera_system`
/// also keeps a HUD that claims this frame's wheel (chat scroll, minimap pan) in front of the camera
/// zoom (M34).
pub fn wheel_zoom_accumulate_system(
    pointer: Res<MousePointer>,
    mode: Res<InputMode>,
    mut remainder: Local<f32>,
    mut owed: ResMut<WheelZoom>,
) {
    if !matches!(*mode, InputMode::World) {
        *remainder = 0.0;
        owed.clear();
        return;
    }
    *remainder += pointer.wheel;
    let notches = remainder.trunc() as i32;
    *remainder -= notches as f32;
    if notches != 0 {
        owed.add_notches(notches);
    }
}

// Drain after the fixed camera update so render-only frames cannot discard scroll input.
pub fn wheel_zoom_drain_system(mut owed: ResMut<WheelZoom>) {
    owed.drain_one();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_loss_cancels_drag_without_a_release_event() {
        let mut app = test_app();
        app.add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .add_plugins(MousePlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ));
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: true,
                    resolution: bevy::window::WindowResolution::new(800, 600),
                    ..default()
                },
                PrimaryWindow,
                CursorOptions::default(),
            ))
            .id();
        app.insert_resource(MousePointer {
            right: true,
            right_dragged: true,
            cursor_pos: Some(Vec2::new(700.0, 300.0)),
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..default()
            },
            ..default()
        });
        app.update();
        app.update();
        let turned = app.world().resource::<ChaseCamera>().yaw;
        assert_ne!(turned, 0.0, "the held drag turns the camera");
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, turned);
        let pointer = app.world().resource::<MousePointer>();
        assert!(!pointer.right);
        assert!(!pointer.right_dragged);
        assert!(pointer.right_track.press_pos.is_none());
        assert!(pointer.cursor_pos.is_none());
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, turned);
    }

    #[test]
    fn an_unfocused_window_still_takes_a_whole_drag() {
        let mut app = test_app();
        app.add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .add_plugins(MousePlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ));
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: false,
                    resolution: bevy::window::WindowResolution::new(800, 600),
                    ..default()
                },
                PrimaryWindow,
                CursorOptions::default(),
            ))
            .id();
        let moved = |position: Vec2| CursorMoved {
            window,
            position,
            delta: None,
        };
        app.world_mut()
            .write_message(moved(Vec2::new(400.0, 300.0)));
        app.update();
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state: ButtonState::Pressed,
            window,
        });
        app.update();
        app.world_mut()
            .write_message(moved(Vec2::new(500.0, 300.0)));
        app.update();
        app.update();
        assert!(app.world().resource::<MousePointer>().right_dragged);
        assert_ne!(app.world().resource::<ChaseCamera>().yaw, 0.0);
    }

    #[test]
    fn locked_drag_uses_motion_when_cursor_position_stays_at_anchor() {
        const ANCHOR: Vec2 = Vec2::new(400.0, 300.0);
        const DELTA: Vec2 = Vec2::new(20.0, -10.0);
        let mut app = test_app();
        app.add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .insert_resource(MousePointer {
                right: true,
                cursor_pos: Some(ANCHOR),
                right_track: DragTrack {
                    press_pos: Some(ANCHOR),
                    ..default()
                },
                ..default()
            })
            .add_systems(Update, collect_mouse_system);
        let window = app
            .world_mut()
            .spawn((
                Window {
                    focused: true,
                    ..default()
                },
                PrimaryWindow,
                CursorOptions {
                    grab_mode: CursorGrabMode::Locked,
                    ..default()
                },
            ))
            .id();
        for count in 1..=3 {
            app.world_mut().write_message(MouseMotion { delta: DELTA });
            app.world_mut().write_message(CursorMoved {
                window,
                position: ANCHOR,
                delta: Some(Vec2::ZERO),
            });
            app.update();
            assert_eq!(
                app.world().resource::<MousePointer>().cursor_pos,
                Some(ANCHOR + DELTA * count as f32)
            );
        }
        app.world_mut()
            .get_mut::<CursorOptions>(window)
            .unwrap()
            .grab_mode = CursorGrabMode::None;
        app.world_mut().write_message(CursorMoved {
            window,
            position: ANCHOR,
            delta: None,
        });
        app.update();
        assert_eq!(
            app.world().resource::<MousePointer>().cursor_pos,
            Some(ANCHOR)
        );
    }

    #[test]
    fn collect_mouse_resets_per_frame_signals() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .add_plugins(MousePlugin);

        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(3.0, 4.0),
        });
        app.world_mut().write_message(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.0,
            y: 1.0,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        let p = app.world().resource::<MousePointer>();
        assert_eq!(p.delta, Vec2::new(3.0, 4.0));
        assert_eq!(p.wheel, 1.0);

        app.update();
        let p = app.world().resource::<MousePointer>();
        assert_eq!(p.delta, Vec2::ZERO);
        assert_eq!(p.wheel, 0.0);
    }

    #[test]
    fn motion_coalesced_into_the_press_frame_is_not_a_drag() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .add_plugins(MousePlugin);

        // The cursor's approach and the button press arrive in one frame (a
        // long frame under load); the click must not be read as a drag.
        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(300.0, 200.0),
        });
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(!app.world().resource::<MousePointer>().left_dragged);

        // Motion on later frames while held is a real drag.
        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(30.0, 0.0),
        });
        app.update();
        assert!(app.world().resource::<MousePointer>().left_dragged);
    }

    #[test]
    fn collect_mouse_button_state_is_sticky() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .add_plugins(MousePlugin);

        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state: ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(app.world().resource::<MousePointer>().right);

        app.update();
        assert!(
            app.world().resource::<MousePointer>().right,
            "button stays pressed across frames until a release event"
        );

        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Right,
            state: ButtonState::Released,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(!app.world().resource::<MousePointer>().right);
    }

    #[test]
    fn mouse_aim_axis_saturates_at_the_window_edges() {
        let size = Vec2::new(800.0, 600.0);
        // Centre of the window is no aim at all.
        assert_eq!(mouse_aim_axis(Vec2::new(400.0, 300.0), size), Vec2::ZERO);

        // Half-way to the right edge reads half deflection, level pitch.
        let mid = mouse_aim_axis(Vec2::new(600.0, 300.0), size);
        assert!(
            (mid.x - 0.5).abs() < 1e-6,
            "half-way right → x=0.5, got {mid}"
        );
        assert!(mid.y.abs() < 1e-6, "level cursor must not pitch: {mid}");

        // Parked past the edge saturates at ±1 in both axes; above centre is +
        // (pitch up), and below centre is −.
        assert_eq!(mouse_aim_axis(Vec2::new(5000.0, -5000.0), size), Vec2::ONE);
        assert_eq!(
            mouse_aim_axis(Vec2::new(-5000.0, 5000.0), size),
            Vec2::new(-1.0, -1.0)
        );

        // A degenerate (unmeasurable) window must not divide by zero.
        assert_eq!(mouse_aim_axis(Vec2::ZERO, Vec2::ZERO), Vec2::ZERO);
    }

    #[test]
    fn mouse_camera_chase_drag_requires_a_held_button() {
        let cursor = Vec2::new(700.0, 300.0); // right of centre in an 800x600 window

        let mut app = aim_test_app(MousePointer {
            right: false,
            cursor_pos: Some(cursor),
            ..Default::default()
        });
        // Frame one carries a zero delta on the real-time clock, so every
        // assertion here rides after a second update.
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().yaw,
            ChaseCamera::default().yaw,
            "a parked button must not turn the camera"
        );

        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(cursor),
            ..Default::default()
        });
        app.update();
        app.update();
        assert!(
            app.world().resource::<ChaseCamera>().yaw > ChaseCamera::default().yaw,
            "cursor right of centre with a button held must turn yaw +"
        );
    }

    #[test]
    fn mouse_camera_aim_follows_the_cursor_quadrants() {
        // Right of centre, vertically centred: yaw only. Under normal axes the eye orbits toward
        // +yaw, turning the view left.
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(700.0, 300.0)),
            ..Default::default()
        });
        let pitch_before = app.world().resource::<ChaseCamera>().pitch;
        app.update();
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert!(chase.yaw > 0.0);
        assert_eq!(chase.pitch, pitch_before, "a level cursor must not pitch");

        // Above centre, horizontally centred: pitch up only (clamped to the
        // mode's band).
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(400.0, 100.0)),
            ..Default::default()
        });
        app.update();
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(chase.yaw, ChaseCamera::default().yaw);
        assert!(
            chase.pitch > pitch_before && chase.pitch <= ChaseCamera::PITCH_MAX,
            "cursor above centre must raise pitch inside the band"
        );
    }

    #[test]
    fn mouse_camera_fp_aim_and_band() {
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(700.0, 100.0)),
            ..Default::default()
        });
        app.insert_resource(CameraMode::FirstPerson);
        app.update();
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert!(chase.yaw > ChaseCamera::default().yaw);
        assert!(
            chase.pitch > ChaseCamera::default().pitch && chase.pitch <= ChaseCamera::FP_PITCH_MAX,
            "first-person aim raises pitch inside the FP band"
        );

        // Below centre pitches down toward FP_PITCH_MIN (never past it).
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(400.0, 590.0)),
            ..Default::default()
        });
        app.insert_resource(CameraMode::FirstPerson);
        app.update();
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert!(chase.pitch < ChaseCamera::default().pitch);
    }

    #[test]
    fn first_person_pointer_publishes_intent_without_a_second_angle_writer() {
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..default()
            },
            cursor_pos: Some(Vec2::new(790.0, 10.0)),
            ..default()
        });
        app.insert_resource(CameraMode::FirstPerson)
            .init_resource::<crate::first_person_aim::FirstPersonAimInput>();
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        let pitch = app.world().resource::<ChaseCamera>().pitch;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, yaw);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
        assert_eq!(
            app.world()
                .resource::<crate::first_person_aim::FirstPersonAimInput>()
                .pointer,
            Vec2::new(-1.0, 1.0)
        );
        *app.world_mut().resource_mut::<MousePointer>() = MousePointer::default();
        app.update();
        assert_eq!(
            app.world()
                .resource::<crate::first_person_aim::FirstPersonAimInput>()
                .pointer,
            Vec2::ZERO
        );
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, yaw);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
    }

    #[test]
    fn mouse_camera_aim_needs_world_input_mode() {
        use kuluu_render_ui::input_mode::ChatBuffer;
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(790.0, 300.0)),
            ..Default::default()
        });
        app.insert_resource(InputMode::Chat(ChatBuffer::empty()));
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().yaw,
            ChaseCamera::default().yaw,
            "a held button while chatting must not turn the camera"
        );
    }

    /// The engaged Commands list stays up for a whole fight, so a right drag turns the camera
    /// under it. A page over the list keeps the drag, and the wheel stays with the list.
    #[test]
    fn a_right_drag_turns_the_camera_under_the_engaged_list_alone() {
        use kuluu_render_ui::input_mode::MenuKind;
        for (page, turns) in [(None, true), (Some(MenuKind::UsableItems), false)] {
            let mut app = aim_test_app(MousePointer {
                right: true,
                right_dragged: true,
                right_track: DragTrack {
                    press_pos: Some(Vec2::new(400.0, 300.0)),
                    ..Default::default()
                },
                cursor_pos: Some(Vec2::new(790.0, 300.0)),
                wheel: 3.0,
                ..Default::default()
            });
            app.init_resource::<WheelZoom>()
                .add_systems(Update, wheel_zoom_accumulate_system);
            let mut stack = screen_edge::tests::engaged_list();
            if let Some(page) = page {
                stack.push(page);
            }
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            app.update();
            assert_eq!(
                app.world().resource::<ChaseCamera>().yaw != ChaseCamera::default().yaw,
                turns,
                "{page:?}"
            );
            assert_eq!(app.world().resource::<WheelZoom>().frames_owed(), 0);
        }
    }

    #[test]
    fn mouse_camera_aim_stops_when_the_cursor_is_claimed_elsewhere() {
        // The minimap pan suppresses camera aim by taking cursor_pos away (it
        // already consumed motion the same way); no position, no aim.
        let mut app = aim_test_app(MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: None,
            ..Default::default()
        });
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().yaw,
            ChaseCamera::default().yaw
        );
    }

    #[test]
    fn the_wheel_buys_frames_of_the_zoom_rate_instead_of_stepping_itself() {
        // Retail's wheel handler touches no focal and knows no camera mode: a scroll becomes
        // `notches × 2` frames owed (RVA 0x25E210), drained toward zero one per frame (RVA 0x25E240).
        // The step itself is the keys' `tick × 6.0`, run once per owed frame by the camera update
        // (`ViewFov::step`), which lives with the keys in `dispatch_movement_system`. So this side of
        // the split must leave the focal alone and owe four 60 Hz ticks per notch, which is two
        // game frames at the 30 FPS baseline pacing: twelve for three notches up, twenty-eight for
        // seven down (`FFXiMain.dll retail-2026-09`, M34).
        for (notches, owed_after_scroll) in [(3.0_f32, 12_i32), (-7.0, -28)] {
            let mut app = test_app();
            app.add_message::<MouseMotion>()
                .add_message::<MouseButtonInput>()
                .add_message::<MouseWheel>()
                .add_message::<CursorMoved>();
            app.add_plugins(MousePlugin)
                .insert_resource(CameraMode::Chase)
                .insert_resource(ChaseCamera::default());

            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(
                    1.0 / kuluu_render_effects::scheduler_runtime::ROUTINE_FPS as f64,
                ),
            ));
            app.insert_resource(Time::<Fixed>::from_hz(
                kuluu_render_effects::scheduler_runtime::ROUTINE_FPS as f64,
            ));
            app.update();
            let rest = app.world().resource::<ViewFov>().focal_length;
            // The scroll frame: the handler adds the frames owed, then the frame function's drain
            // takes one of them.
            app.world_mut().write_message(MouseWheel {
                phase: bevy::input::touch::TouchPhase::Moved,
                unit: bevy::input::mouse::MouseScrollUnit::Line,
                x: 0.0,
                y: notches,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            assert_eq!(
                app.world().resource::<WheelZoom>().frames_owed(),
                owed_after_scroll - owed_after_scroll.signum()
            );

            // And it is a duration: exactly `|owed|` frames in total, each of them drain-only.
            let mut frames = 1;
            while app.world().resource::<WheelZoom>().frames_owed() != 0 && frames < 40 {
                app.update();
                frames += 1;
            }
            assert_eq!(frames, owed_after_scroll.abs());
            assert_eq!(
                app.world().resource::<ViewFov>().focal_length,
                rest,
                "the wheel side must not integrate the focal at all"
            );
        }
    }

    #[test]
    fn mouse_camera_never_moves_the_chase_distance() {
        // One zoom law only: pending wheel leaves the rig's distance alone in every camera mode.
        for (wheel, mode) in [
            (3.0, CameraMode::Chase),
            (-100.0, CameraMode::Chase),
            (5.0, CameraMode::FirstPerson),
        ] {
            let mut app = test_app();
            app.insert_resource(MousePointer {
                wheel,
                ..Default::default()
            })
            .insert_resource(mode)
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, mouse_camera_system);
            app.update();
            assert_eq!(
                app.world().resource::<ChaseCamera>().distance,
                ChaseCamera::default().distance,
                "wheel {wheel} moved the chase distance in {mode:?}"
            );
        }
    }

    fn ordered_app() -> App {
        let mut app = test_app();
        app.add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .add_message::<WindowEvent>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(10),
            ))
            .add_plugins(MousePlugin);
        app
    }

    fn ordered_event(app: &mut App, event: WindowEvent) {
        app.world_mut().write_message(event.clone());
        match event {
            WindowEvent::MouseMotion(event) => {
                app.world_mut().write_message(event);
            }
            WindowEvent::MouseButtonInput(event) => {
                app.world_mut().write_message(event);
            }
            WindowEvent::CursorMoved(event) => {
                app.world_mut().write_message(event);
            }
            WindowEvent::MouseWheel(event) => {
                app.world_mut().write_message(event);
            }
            _ => panic!("unsupported ordered pointer fixture"),
        }
    }

    fn ordered_button(state: ButtonState) -> WindowEvent {
        WindowEvent::MouseButtonInput(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window: Entity::PLACEHOLDER,
        })
    }

    fn ordered_cursor(position: Vec2) -> WindowEvent {
        WindowEvent::CursorMoved(CursorMoved {
            position,
            delta: None,
            window: Entity::PLACEHOLDER,
        })
    }

    #[test]
    fn ordered_release_uses_motion_only_input_and_clears_its_witness_next_frame() {
        let mut app = ordered_app();
        ordered_event(&mut app, ordered_button(ButtonState::Pressed));
        app.update();
        ordered_event(
            &mut app,
            WindowEvent::MouseMotion(MouseMotion {
                delta: Vec2::new(9.0, 0.0),
            }),
        );
        ordered_event(&mut app, ordered_button(ButtonState::Released));
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert!(!pointer.left && !pointer.left_dragged);
        assert!(pointer.left_released_after_drag);
        assert_eq!(pointer.left_track.press_pos, None);
        app.update();
        assert!(
            !app.world()
                .resource::<MousePointer>()
                .left_released_after_drag
        );
    }

    #[test]
    fn ordered_press_and_release_ignore_approach_and_later_motion() {
        let mut app = ordered_app();
        ordered_event(&mut app, ordered_cursor(Vec2::new(200.0, 100.0)));
        ordered_event(&mut app, ordered_button(ButtonState::Pressed));
        ordered_event(&mut app, ordered_button(ButtonState::Released));
        ordered_event(&mut app, ordered_cursor(Vec2::new(500.0, 100.0)));
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert!(!pointer.left_released_after_drag);
        assert_eq!(pointer.cursor_pos, Some(Vec2::new(500.0, 100.0)));
    }

    #[test]
    fn ordered_drag_can_begin_and_end_between_frames() {
        let mut app = ordered_app();
        ordered_event(&mut app, ordered_cursor(Vec2::ZERO));
        ordered_event(&mut app, ordered_button(ButtonState::Pressed));
        ordered_event(&mut app, ordered_cursor(Vec2::new(9.0, 0.0)));
        ordered_event(&mut app, ordered_button(ButtonState::Released));
        app.update();
        assert!(
            app.world()
                .resource::<MousePointer>()
                .left_released_after_drag
        );
    }

    #[test]
    fn ordered_locked_motion_is_not_applied_twice_from_mirrored_queues() {
        for distance in [5.0, 9.0] {
            let mut app = ordered_app();
            let window = Window {
                focused: true,
                ..default()
            };
            app.world_mut().spawn((
                window,
                PrimaryWindow,
                CursorOptions {
                    grab_mode: CursorGrabMode::Locked,
                    ..default()
                },
            ));
            app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::ZERO);
            ordered_event(&mut app, ordered_button(ButtonState::Pressed));
            app.update();
            ordered_event(
                &mut app,
                WindowEvent::MouseMotion(MouseMotion {
                    delta: Vec2::new(distance, 0.0),
                }),
            );
            ordered_event(&mut app, ordered_cursor(Vec2::ZERO));
            ordered_event(&mut app, ordered_button(ButtonState::Released));
            ordered_event(&mut app, ordered_cursor(Vec2::new(500.0, 100.0)));
            app.update();
            let pointer = app.world().resource::<MousePointer>();
            assert_eq!(pointer.left_released_after_drag, distance > 8.0);
            assert_eq!(pointer.delta, Vec2::new(distance, 0.0));
            assert_eq!(pointer.cursor_pos, Some(Vec2::new(500.0, 100.0)));
        }
    }

    #[test]
    fn ordered_batches_advance_the_hold_clock_once_per_frame() {
        let mut app = ordered_app();
        ordered_event(&mut app, ordered_button(ButtonState::Pressed));
        app.update();
        let before = app.world().resource::<MousePointer>().left_track.held_secs;
        for _ in 0..30 {
            ordered_event(
                &mut app,
                WindowEvent::MouseMotion(MouseMotion { delta: Vec2::ZERO }),
            );
        }
        app.update();
        let after = app.world().resource::<MousePointer>().left_track.held_secs;
        assert!((after - before - app.world().resource::<Time>().delta_secs()).abs() < 1e-6);
    }

    #[test]
    fn focus_loss_discards_ordered_input_without_replay_on_regain() {
        let mut app = ordered_app();
        let window = Window {
            focused: true,
            ..default()
        };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.update();
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        ordered_event(&mut app, ordered_button(ButtonState::Pressed));
        ordered_event(&mut app, ordered_cursor(Vec2::new(500.0, 100.0)));
        app.update();
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert!(!pointer.left && !pointer.left_dragged);
        assert_eq!(pointer.cursor_pos, None);
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);

        app.init_resource::<InputMode>();
        app.init_resource::<ViewFov>();
        app.insert_resource(SceneState::default());
        app
    }

    /// A chase-mode app with an explicit 800x600 primary window, for the
    /// position-based aim: `pointer` is inserted verbatim.
    fn aim_test_app(pointer: MousePointer) -> App {
        let mut app = test_app();
        let mut window = Window::default();
        window.resolution = bevy::window::WindowResolution::new(800, 600);
        app.world_mut().spawn((window, PrimaryWindow));
        app.insert_resource(pointer)
            .insert_resource(CameraMode::Chase)
            .insert_resource(ChaseCamera::default())
            .insert_resource(normal_axes())
            .add_systems(Update, mouse_camera_system);
        app
    }

    fn normal_axes() -> crate::camera::CameraAxes {
        use crate::camera::AxisSense;
        crate::camera::CameraAxes {
            third_person_x: AxisSense::Normal,
            third_person_y: AxisSense::Normal,
            ..Default::default()
        }
    }

    /// The drag follows the current view's axis choices. The reference's default inverted
    /// third-person axes reverse it: a cursor right of the press turns the view right, and one below
    /// it tilts the view down. First person reads its own axes.
    #[test]
    fn mouse_camera_drag_follows_the_axis_choices() {
        let drag_in = |mode: CameraMode, axes: crate::camera::CameraAxes, cursor: Vec2| {
            let mut app = aim_test_app(MousePointer {
                right: true,
                right_dragged: true,
                right_track: DragTrack {
                    press_pos: Some(Vec2::new(400.0, 300.0)),
                    ..Default::default()
                },
                cursor_pos: Some(cursor),
                ..Default::default()
            });
            app.insert_resource(axes).insert_resource(mode);
            let before = {
                let chase = app.world().resource::<ChaseCamera>();
                (chase.yaw, chase.pitch)
            };
            app.update();
            app.update();
            let after = app.world().resource::<ChaseCamera>();
            (after.yaw - before.0, after.pitch - before.1)
        };
        let drag = |axes, cursor| drag_in(CameraMode::Chase, axes, cursor);
        let right = Vec2::new(500.0, 300.0);
        let below = Vec2::new(400.0, 400.0);
        assert!(drag(normal_axes(), right).0 > 0.0);
        assert!(drag(normal_axes(), below).1 < 0.0);
        let inverted = crate::camera::CameraAxes::default();
        assert!(
            drag(inverted, right).0 < 0.0,
            "inverted right drag turns the view right"
        );
        assert!(
            drag(inverted, below).1 > 0.0,
            "inverted down drag lifts the eye"
        );

        use crate::camera::AxisSense;
        let first_inverted = crate::camera::CameraAxes {
            first_person_x: AxisSense::Inverted,
            first_person_y: AxisSense::Inverted,
            ..normal_axes()
        };
        let fp = |axes, cursor| drag_in(CameraMode::FirstPerson, axes, cursor);
        assert!(fp(normal_axes(), right).0 > 0.0);
        assert!(fp(first_inverted, right).0 < 0.0);
        assert!(fp(normal_axes(), below).1 < 0.0);
        assert!(fp(first_inverted, below).1 > 0.0);
    }

    #[test]
    fn collect_mouse_zeros_signals_when_input_mode_is_not_world() {
        use kuluu_render_ui::input_mode::ChatBuffer;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .insert_resource(InputMode::Chat(ChatBuffer::empty()))
            .init_resource::<SceneState>()
            .add_plugins(MousePlugin);

        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(10.0, 0.0),
        });
        app.update();
        assert_eq!(
            app.world().resource::<MousePointer>().delta,
            Vec2::ZERO,
            "non-World input mode suppresses motion delta"
        );
    }

    #[test]
    fn a_free_running_actor_orbits_at_the_same_angular_rate_at_every_radius() {
        // The byte is 1 from the constructor, so this is what retail does unless authored motion
        // clears it: rate per second is radius-independent.
        let near =
            camera_orbit_yaw_rate_rad_per_sec(1.0, true, Some(CAMERA_ORBIT_NOMINAL_RADIUS_YALMS));
        let far = camera_orbit_yaw_rate_rad_per_sec(1.0, true, Some(24.0));
        assert!(
            (near - far).abs() < 1e-6 && (near - CAMERA_ORBIT_RATE_RAD_PER_SEC).abs() < 1e-6,
            "free-run orbit must hold {CAMERA_ORBIT_RATE_RAD_PER_SEC} rad/s at any radius, near={near} far={far}"
        );
    }

    #[test]
    fn only_an_actor_byte_of_zero_makes_a_closer_rig_turn_faster() {
        let rate = |radius: f32| camera_orbit_yaw_rate_rad_per_sec(1.0, false, Some(radius));
        assert!(
            (rate(CAMERA_ORBIT_NOMINAL_RADIUS_YALMS) - CAMERA_ORBIT_RATE_RAD_PER_SEC).abs() < 1e-6
        );
        // Halving the rig radius must exactly double the angular rate: constant tangential speed.
        let half = rate(CAMERA_ORBIT_NOMINAL_RADIUS_YALMS / 2.0);
        let base = rate(CAMERA_ORBIT_NOMINAL_RADIUS_YALMS);
        assert!(
            (half - 2.0 * base).abs() <= 1e-6 * base,
            "the normalising arm must double the angular rate when the rig halves: half={half} base={base}"
        );
    }

    #[test]
    fn height_axis_rises_at_world_rate_not_angular_rate() {
        // At zero elevation the polar rig maps the world-space rise straight onto
        // an angle, so one second of a fully deflected axis must lift the eye by
        // `CAMERA_EYE_RISE_YALMS_PER_SEC` whatever the radius.
        let rise =
            |radius: f32| camera_height_pitch_rate_rad_per_sec(1.0, 0.0, Some(radius)) * radius;
        let near = rise(CAMERA_ORBIT_NOMINAL_RADIUS_YALMS);
        let far = rise(18.0);
        assert!((near - far).abs() < 1e-4 && (near - CAMERA_EYE_RISE_YALMS_PER_SEC).abs() < 1e-4);
    }

    #[test]
    fn drag_engagement_measures_displacement_from_the_press_anchor() {
        let anchor = Vec2::new(400.0, 300.0);
        let mut track = DragTrack {
            press_pos: Some(anchor),
            ..Default::default()
        };
        let mut dragged = false;
        // Six pixels from the press sits inside `DRAG_ENGAGE_PX_SQ`: what counts is where the cursor
        // ended up, not how far it moved in this frame.
        update_drag_engagement(
            true,
            &mut dragged,
            &mut track,
            Some(Vec2::new(406.0, 300.0)),
            Vec2::new(9.0, 0.0),
            1.0 / 60.0,
        );
        assert!(!dragged, "six pixels from the anchor must not engage");
        update_drag_engagement(
            true,
            &mut dragged,
            &mut track,
            Some(Vec2::new(409.0, 300.0)),
            Vec2::ZERO,
            1.0 / 60.0,
        );
        assert!(dragged, "nine pixels from the anchor must engage");

        // Wandering about inside the gate never engages either: once retail has an anchor it does not
        // accumulate travel.
        let mut track = DragTrack {
            press_pos: Some(anchor),
            ..Default::default()
        };
        let mut dragged = false;
        for (step, pos) in [(8.0, 407.0), (-8.0, 399.0), (8.0, 405.0)] {
            update_drag_engagement(
                true,
                &mut dragged,
                &mut track,
                Some(Vec2::new(pos, 300.0)),
                Vec2::new(step, 0.0),
                1.0 / 60.0,
            );
        }
        assert!(!dragged, "travel that ends inside the gate must not engage");

        // Release drops engagement and re-arms both arms.
        update_drag_engagement(
            false,
            &mut dragged,
            &mut track,
            Some(Vec2::new(700.0, 300.0)),
            Vec2::ZERO,
            1.0 / 60.0,
        );
        assert!(!dragged);
        assert_eq!(track.held_secs, 0.0);
        assert_eq!(track.press_pos, None);
    }

    #[test]
    fn drag_engagement_hold_arm_runs_out_at_twenty_five_ticks() {
        // Pressed with no cursor sample yet: the distance arm has nothing to measure, so only retail's
        // countdown can engage it - and it must take the whole 25 tick units.
        let mut track = DragTrack::default();
        let mut dragged = false;
        update_drag_engagement(
            true,
            &mut dragged,
            &mut track,
            None,
            Vec2::ZERO,
            DRAG_ENGAGE_HOLD_SECS - 0.01,
        );
        assert!(!dragged, "a hold short of the countdown must not engage");
        update_drag_engagement(true, &mut dragged, &mut track, None, Vec2::ZERO, 0.01);
        assert!(
            dragged,
            "the countdown arm must engage at 25 tick units (~0.42 s)"
        );
    }

    #[test]
    fn mouse_drag_aim_axis_saturates_at_a_fifth_of_the_extent() {
        let size = Vec2::new(800.0, 600.0);
        let anchor = Vec2::new(400.0, 300.0);
        assert_eq!(
            mouse_drag_aim_axis(anchor, anchor, size, DRAG_SATURATION_FRACTION),
            Vec2::ZERO
        );

        // A fifth of an 800-wide extent is 160 px, which `mouse_drag_aim_axis` clamps to +/-1, so half
        // that distance -- 80 px right of the press -- must read half deflection.
        let mid = mouse_drag_aim_axis(
            Vec2::new(480.0, 300.0),
            anchor,
            size,
            DRAG_SATURATION_FRACTION,
        );
        assert!((mid.x - 0.5).abs() < 1e-5 && mid.y.abs() < 1e-5, "{mid}");
        let edge = mouse_drag_aim_axis(
            Vec2::new(560.0, 300.0),
            anchor,
            size,
            DRAG_SATURATION_FRACTION,
        );
        assert!((edge.x - 1.0).abs() < 1e-5, "{edge}");

        // Screen-down stays negative pitch here as everywhere else: a fifth of the height (120 px)
        // down pins it to -1.
        let down = mouse_drag_aim_axis(
            Vec2::new(400.0, 420.0),
            anchor,
            size,
            DRAG_SATURATION_FRACTION,
        );
        assert!(down.x.abs() < 1e-5 && (down.y + 1.0).abs() < 1e-5, "{down}");

        // `LEFT_DRAG_SATURATION_FRACTION` is a twenty-first rather than a fifth of the extent, so it
        // pins nearly three times sooner for the same offset.
        let left_at_40 = mouse_drag_aim_axis(
            Vec2::new(440.0, 300.0),
            anchor,
            size,
            LEFT_DRAG_SATURATION_FRACTION,
        );
        assert!(
            (left_at_40.x - 1.0).abs() < 1e-5,
            "left must already be pinned at 40 px: {left_at_40}"
        );
        let left_half = mouse_drag_aim_axis(
            Vec2::new(400.0 + size.x / 42.0, 300.0),
            anchor,
            size,
            LEFT_DRAG_SATURATION_FRACTION,
        );
        assert!((left_half.x - 0.5).abs() < 1e-3, "{left_half}");

        // A degenerate extent must not divide by zero.
        assert_eq!(
            mouse_drag_aim_axis(Vec2::ZERO, Vec2::ZERO, Vec2::ZERO, DRAG_SATURATION_FRACTION),
            Vec2::ZERO
        );
    }

    /// The walk a 16:9 test window publishes for a left drag pressed at `press` and now at `cursor`.
    fn walk_for(control: MouseControl, press: Vec2, cursor: Vec2, pointer: MousePointer) -> Vec2 {
        let mut app = test_app();
        let mut window = Window::default();
        window.resolution = bevy::window::WindowResolution::new(1280, 720);
        app.world_mut().spawn((window, PrimaryWindow));
        app.insert_resource(MousePointer {
            left: true,
            left_dragged: true,
            left_track: DragTrack {
                press_pos: Some(press),
                ..Default::default()
            },
            cursor_pos: Some(cursor),
            ..pointer
        })
        .insert_resource(CameraMode::Chase)
        .insert_resource(control)
        .insert_resource(MouseButtonRoles::LeftWalks)
        .init_resource::<PointerWalk>()
        .add_systems(Update, pointer_walk_system);
        app.update();
        app.world().resource::<PointerWalk>().0
    }

    #[test]
    fn a_left_drag_walks_past_a_twenty_first_of_the_window() {
        let window = Vec2::new(1280.0, 720.0);
        let from = Vec2::new(640.0, 360.0);
        let walk = |dx: f32, dy: f32| pointer_walk_axes(from + Vec2::new(dx, dy), from, window);
        // The reference: 60 px across and 34 px up or down did not walk; 61 and 35 did.
        assert_eq!(walk(60.0, 0.0), Vec2::ZERO);
        assert_eq!(walk(61.0, 0.0), Vec2::new(1.0, 0.0));
        assert_eq!(walk(-61.0, 0.0), Vec2::new(-1.0, 0.0));
        assert_eq!(walk(0.0, -34.0), Vec2::ZERO);
        assert_eq!(walk(0.0, -35.0), Vec2::new(0.0, 1.0), "up walks forward");
        assert_eq!(walk(0.0, 35.0), Vec2::new(0.0, -1.0), "down walks backward");
        assert_eq!(walk(80.0, -80.0), Vec2::new(1.0, 1.0));
    }

    #[test]
    fn mouse_control_types_measure_from_the_press_point_or_the_centre() {
        // The reference's discriminating drags: (press, cursor, Type 1 walk, Type 2 walk).
        let table = [
            ((900.0, 360.0), (820.0, 360.0), (-1.0, 0.0), (1.0, 0.0)),
            ((640.0, 600.0), (640.0, 520.0), (0.0, 1.0), (0.0, -1.0)),
            ((400.0, 200.0), (480.0, 200.0), (1.0, 0.0), (-1.0, 1.0)),
            ((640.0, 360.0), (720.0, 360.0), (1.0, 0.0), (1.0, 0.0)),
            ((640.0, 360.0), (640.0, 280.0), (0.0, 1.0), (0.0, 1.0)),
        ];
        for (press, cursor, type_1, type_2) in table {
            let press = Vec2::from(press);
            let cursor = Vec2::from(cursor);
            assert_eq!(
                walk_for(MouseControl::Type1, press, cursor, MousePointer::default()),
                Vec2::from(type_1),
                "Type 1 {press} -> {cursor}"
            );
            assert_eq!(
                walk_for(MouseControl::Type2, press, cursor, MousePointer::default()),
                Vec2::from(type_2),
                "Type 2 {press} -> {cursor}"
            );
        }
    }

    /// Which of camera yaw and walk a held drag of one button produces.
    fn drag_effect(roles: MouseButtonRoles, button: MouseButton) -> (bool, bool) {
        let track = DragTrack {
            press_pos: Some(Vec2::new(400.0, 300.0)),
            ..Default::default()
        };
        let mut pointer = MousePointer {
            cursor_pos: Some(Vec2::new(520.0, 300.0)),
            left_track: track,
            right_track: track,
            middle_track: track,
            ..Default::default()
        };
        match button {
            MouseButton::Left => (pointer.left, pointer.left_dragged) = (true, true),
            MouseButton::Right => (pointer.right, pointer.right_dragged) = (true, true),
            _ => pointer.middle = true,
        }
        let mut app = aim_test_app(pointer);
        app.insert_resource(roles)
            .init_resource::<PointerWalk>()
            .add_systems(Update, pointer_walk_system)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ));
        app.update();
        app.update();
        (
            app.world().resource::<ChaseCamera>().yaw != 0.0,
            app.world().resource::<PointerWalk>().0 != Vec2::ZERO,
        )
    }

    #[test]
    fn keyboard_size_roles_pick_the_camera_and_walk_buttons() {
        use MouseButton::{Left, Middle, Right};
        use MouseButtonRoles::{LeftWalks, MiddleWalks};
        for (roles, button, turns, walks) in [
            (MiddleWalks, Left, true, false),
            (MiddleWalks, Right, true, false),
            (MiddleWalks, Middle, false, true),
            (LeftWalks, Left, false, true),
            (LeftWalks, Right, true, false),
            (LeftWalks, Middle, false, false),
        ] {
            assert_eq!(
                drag_effect(roles, button),
                (turns, walks),
                "{roles:?} {button:?}"
            );
        }
    }

    #[test]
    fn a_role_change_cancels_the_held_button() {
        let mut app = test_app();
        app.add_message::<MouseMotion>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .add_plugins(MousePlugin);
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Middle,
            state: ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(app.world().resource::<MousePointer>().middle);
        app.insert_resource(MouseButtonRoles::LeftWalks);
        app.update();
        let pointer = app.world().resource::<MousePointer>();
        assert!(!pointer.middle && !pointer.middle_released);
    }

    #[test]
    fn a_left_and_right_hold_walks_nowhere() {
        let press = Vec2::new(640.0, 360.0);
        let cursor = Vec2::new(760.0, 360.0);
        let both = MousePointer {
            right: true,
            ..Default::default()
        };
        assert_eq!(
            walk_for(MouseControl::Type1, press, cursor, both),
            Vec2::ZERO
        );
    }

    #[test]
    fn a_third_person_left_walk_drag_leaves_the_camera_alone() {
        let mut app = aim_test_app(MousePointer {
            left: true,
            left_dragged: true,
            left_track: DragTrack {
                press_pos: Some(Vec2::new(400.0, 300.0)),
                ..Default::default()
            },
            cursor_pos: Some(Vec2::new(520.0, 200.0)),
            ..Default::default()
        });
        let before = {
            let chase = app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch)
        };
        app.insert_resource(MouseButtonRoles::LeftWalks);
        app.update();
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!((chase.yaw, chase.pitch), before);
    }

    const TYPE2_WINDOW: Vec2 = Vec2::new(1280.0, 720.0);
    const TYPE2_CENTRE: Vec2 = Vec2::new(640.0, 360.0);
    // Reference per-frame steps at 30 FPS and 1280x720
    // (docs/mouse-cam-type2-drag-origin-observations-implement-d433-w66-20261225.json): the yaw step
    // for a cursor 36.5 px left and 43.5 px right of the reference origin, and the eye height step
    // in yalms for one 75 px below it.
    const REF_YAW_36_PX: f32 = 0.00807;
    const REF_YAW_43_PX: f32 = 0.0096;
    const REF_RISE_75_PX: f32 = 0.11409;

    fn held_right(press: Vec2, cursor: Vec2) -> MousePointer {
        MousePointer {
            right: true,
            right_dragged: true,
            right_track: DragTrack {
                press_pos: Some(press),
                ..default()
            },
            cursor_pos: Some(cursor),
            ..default()
        }
    }

    /// A 1280x720 camera app at 30 FPS with the reference's default inverted axes.
    fn camera_drag_app(control: MouseControl, pointer: MousePointer) -> App {
        let mut app = aim_test_app(pointer);
        app.insert_resource(control)
            .insert_resource(crate::camera::CameraAxes::default())
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ));
        set_window_size(&mut app, TYPE2_WINDOW);
        app.update();
        app
    }

    fn set_window_size(app: &mut App, size: Vec2) {
        let mut windows = app
            .world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>();
        windows
            .single_mut(app.world_mut())
            .unwrap()
            .resolution
            .set(size.x, size.y);
    }

    /// One frame's yaw change and eye rise in yalms.
    fn camera_frame(app: &mut App) -> Vec2 {
        let (yaw, pitch, radius) = {
            let chase = app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch, chase.orbit_radius())
        };
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        Vec2::new(
            chase.yaw - yaw,
            (chase.pitch - pitch) * radius / pitch.cos(),
        )
    }

    fn drag_frame(control: MouseControl, press: Vec2, cursor: Vec2) -> Vec2 {
        camera_frame(&mut camera_drag_app(control, held_right(press, cursor)))
    }

    #[test]
    fn a_type_2_right_drag_from_a_centre_press_turns_as_type_1_does() {
        for offset in [Vec2::new(120.0, 0.0), Vec2::new(0.0, -120.0)] {
            let cursor = TYPE2_CENTRE + offset;
            let type_2 = drag_frame(MouseControl::Type2, TYPE2_CENTRE, cursor);
            assert_eq!(
                type_2,
                drag_frame(MouseControl::Type1, TYPE2_CENTRE, cursor)
            );
            assert_ne!(type_2, Vec2::ZERO);
        }
        let still = drag_frame(MouseControl::Type2, TYPE2_CENTRE, TYPE2_CENTRE);
        assert_eq!(still, Vec2::ZERO, "the reference offset is not copied");
    }

    #[test]
    fn a_type_2_right_drag_turns_from_the_window_centre_after_an_off_centre_press() {
        let press = Vec2::new(940.0, 360.0);
        for (dx, step) in [(-36.5, REF_YAW_36_PX), (43.5, -REF_YAW_43_PX)] {
            let frame = drag_frame(MouseControl::Type2, press, TYPE2_CENTRE + Vec2::X * dx);
            assert!((frame.x - step).abs() < 3e-4, "{dx} px turned {frame}");
            assert_eq!(frame.y, 0.0);
        }
    }

    #[test]
    fn a_type_2_right_drag_tilts_from_the_window_centre_after_an_off_centre_press() {
        for press in [Vec2::new(640.0, 130.0), Vec2::new(640.0, 560.0)] {
            let cursor = TYPE2_CENTRE + Vec2::Y * 75.0;
            let frame = drag_frame(MouseControl::Type2, press, cursor);
            assert!((frame.y - REF_RISE_75_PX).abs() < 4e-3, "{press}: {frame}");
            assert_eq!(frame.x, 0.0);
        }
    }

    /// Both engagement arms run here: a press that never travels engages by the hold countdown, and
    /// the camera then moves although the cursor stays on the press.
    #[test]
    fn a_still_off_centre_type_2_right_press_moves_the_camera_after_the_hold() {
        let cursor = TYPE2_CENTRE + Vec2::new(-36.5, 75.0);
        for control in [MouseControl::Type1, MouseControl::Type2] {
            let mut app = test_app();
            app.add_message::<MouseMotion>()
                .add_message::<MouseButtonInput>()
                .add_message::<MouseWheel>()
                .add_message::<CursorMoved>()
                .add_plugins(MousePlugin)
                .insert_resource(control)
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_secs_f64(1.0 / 30.0),
                ));
            let mut window = Window::default();
            window.resolution = bevy::window::WindowResolution::new(1280, 720);
            let window = app.world_mut().spawn((window, PrimaryWindow)).id();
            app.world_mut().write_message(CursorMoved {
                window,
                position: cursor,
                delta: None,
            });
            app.update();
            app.world_mut().write_message(MouseButtonInput {
                button: MouseButton::Right,
                state: ButtonState::Pressed,
                window,
            });
            for _ in 0..10 {
                assert_eq!(camera_frame(&mut app), Vec2::ZERO, "before the hold ends");
            }
            for _ in 0..5 {
                camera_frame(&mut app);
            }
            let frame = camera_frame(&mut app);
            match control {
                MouseControl::Type1 => assert_eq!(frame, Vec2::ZERO),
                MouseControl::Type2 => {
                    assert!((frame.x - REF_YAW_36_PX).abs() < 3e-4, "{frame}");
                    assert!((frame.y - REF_RISE_75_PX).abs() < 4e-3, "{frame}");
                }
            }
        }
    }

    #[test]
    fn a_resize_during_a_type_2_right_drag_moves_the_origin_with_the_centre() {
        let cursor = Vec2::new(500.0, 360.0);
        let mut app = camera_drag_app(MouseControl::Type2, held_right(TYPE2_CENTRE, cursor));
        let before = camera_frame(&mut app);
        assert!(before.x > 0.0, "left of the centre: {before}");
        assert_eq!(before.y, 0.0);
        set_window_size(&mut app, Vec2::new(800.0, 600.0));
        let after = camera_frame(&mut app);
        assert!(after.x < 0.0, "right of the new centre: {after}");
        assert!(after.y > 0.0, "below the new centre: {after}");
    }

    #[test]
    fn a_type_1_drag_measures_from_the_press_point() {
        let press = Vec2::new(940.0, 560.0);
        assert_eq!(drag_frame(MouseControl::Type1, press, press), Vec2::ZERO);
        let right_of_press = drag_frame(MouseControl::Type1, press, press + Vec2::X * 43.5);
        assert!((right_of_press.x + REF_YAW_43_PX).abs() < 3e-4);
        assert_eq!(right_of_press.y, 0.0);
    }

    #[test]
    fn a_type_2_first_person_or_left_camera_drag_measures_from_the_centre() {
        let press = Vec2::new(940.0, 560.0);
        let mut first_person = camera_drag_app(MouseControl::Type2, held_right(press, press));
        first_person.insert_resource(CameraMode::FirstPerson);
        assert_ne!(camera_frame(&mut first_person), Vec2::ZERO);

        let mut left = held_right(press, press);
        (left.left, left.left_dragged, left.left_track) = (true, true, left.right_track);
        (left.right, left.right_dragged) = (false, false);
        let mut left_drag = camera_drag_app(MouseControl::Type2, left);
        assert_ne!(camera_frame(&mut left_drag), Vec2::ZERO);
    }

    #[test]
    fn a_second_press_at_compact_2_keeps_the_first_anchor() {
        let first = Vec2::new(940.0, 360.0);
        let mut app = camera_drag_app(MouseControl::Type1, held_right(first, first));
        assert_eq!(camera_frame(&mut app), Vec2::ZERO);

        // The left button goes down somewhere else while the right one is held.
        let second = first + Vec2::X * 43.5;
        let mut both = held_right(first, second);
        (both.left, both.left_dragged) = (true, true);
        both.left_track.press_pos = Some(second);
        app.insert_resource(both);
        let frame = camera_frame(&mut app);
        assert!(frame.x != 0.0, "measured from the first press: {frame}");
    }

    #[test]
    fn a_right_drag_matches_the_reference_ramp_and_hold() {
        // Reference t1-rdrag at 1280x720 and 30 FPS: the cursor moves 10 px a frame from the press
        // to +120 px, holds there, and releases twelve frames later. The yaw ended +0.480.
        let mut app = test_app();
        let mut window = Window::default();
        window.resolution = bevy::window::WindowResolution::new(1280, 720);
        app.world_mut().spawn((window, PrimaryWindow));
        let press = Vec2::new(640.0, 360.0);
        app.insert_resource(CameraMode::Chase)
            .insert_resource(ChaseCamera::default())
            .insert_resource(normal_axes())
            .init_resource::<MousePointer>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ))
            .add_systems(Update, mouse_camera_system);
        app.update();
        app.update();
        let start = app.world().resource::<ChaseCamera>().yaw;
        let mut offsets: Vec<f32> = (1..=12).map(|i| 10.0 * i as f32).collect();
        offsets.extend([120.0; 12]);
        for offset in offsets {
            // Retail engages the drag once the cursor is more than 8 px from the press.
            app.insert_resource(MousePointer {
                right: true,
                right_dragged: offset > 8.0,
                right_track: DragTrack {
                    press_pos: Some(press),
                    ..Default::default()
                },
                cursor_pos: Some(press + Vec2::new(offset, 0.0)),
                ..Default::default()
            });
            app.update();
        }
        let turned = app.world().resource::<ChaseCamera>().yaw - start;
        assert!((turned - 0.480).abs() < 0.03, "right drag turned {turned}");
    }
}
