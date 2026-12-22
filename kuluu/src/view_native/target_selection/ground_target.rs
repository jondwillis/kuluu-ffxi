//! The ground point of a ground-target spell: Ctrl or Alt with an arrow moves it,
//! relative to the camera, by the `/groundtargetst` step
//! (docs/groundtargetst-pointer-paired-observations-20261202.json, the reference half,
//! and docs/groundtargetst-research-20261202.md).
//!
//! The point lives in the sub-target cursor state, so cancel, confirm, a zone change,
//! death and leaving the game discard it with the cursor.

use bevy::input::keyboard::Key;
use bevy::prelude::*;
use kuluu_render::area_effect_indicator::GROUND_SPELL_FLAG;
use kuluu_render::input_mode::{GroundPoint, SubTargetAction, SubTargetState};
use kuluu_render::{InputMode, SceneState};
use kuluu_snapshot::Vec3 as WireVec3;

use crate::view_native::client_options::ClientOptions;

/// Yalms per 1/60 s tick for each unit of the increment.
const YALMS_PER_TICK: f32 = 0.01;

/// A held move fires again after more than this many ticks...
const REPEAT_DELAY_TICKS: u32 = 16;
/// ...and the count restarts here, so later moves come every second frame at 30 FPS.
const REPEAT_RESTART_TICKS: u32 = 14;

/// The move keys, each with its step in the camera frame: x right, y forward.
const MOVE_KEYS: [(KeyCode, Vec2); 4] = [
    (KeyCode::ArrowUp, Vec2::Y),
    (KeyCode::ArrowDown, Vec2::NEG_Y),
    (KeyCode::ArrowLeft, Vec2::NEG_X),
    (KeyCode::ArrowRight, Vec2::X),
];

/// Whether the camera keys must leave the held Ctrl or Alt chords to the ground point.
pub(crate) fn holds_camera_keys(mode: &InputMode, held: &ButtonInput<KeyCode>) -> bool {
    matches!(mode, InputMode::SubTarget(state) if state.ground_spell) && modifier_held(held)
}

fn modifier_held(held: &ButtonInput<KeyCode>) -> bool {
    [
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
        KeyCode::AltLeft,
        KeyCode::AltRight,
    ]
    .into_iter()
    .any(|k| held.pressed(k))
}

/// Whether `state` is a pick for a spell that lands on the ground.
pub(crate) fn is_ground_spell(
    state: &SubTargetState,
    catalog: &kuluu_render::spell_catalog::OriginalSpellCatalog,
) -> bool {
    let SubTargetAction::Spell(spell) = state.action else {
        return false;
    };
    catalog
        .entry(ffxi_dat::spell_catalog::SpellId(spell))
        .is_ok_and(|e| e.cost_restriction_flags & GROUND_SPELL_FLAG != 0)
}

/// Whether the key handling must leave `key` to the ground point.
pub(crate) fn consumes(
    state: &SubTargetState,
    key: &Key,
    held: Option<&ButtonInput<KeyCode>>,
) -> bool {
    state.ground_spell
        && matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
        )
        && held.is_some_and(modifier_held)
}

/// One press and hold of a move key.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Repeat(Option<u32>);

impl Repeat {
    /// Whether this frame moves. `ticks` is the frame length in 1/60 s.
    fn step(&mut self, pressed: bool, ticks: u32) -> bool {
        if !pressed {
            self.0 = None;
            return false;
        }
        let Some(count) = self.0 else {
            self.0 = Some(0);
            return true;
        };
        let count = count + ticks;
        let fire = count > REPEAT_DELAY_TICKS;
        self.0 = Some(if fire { REPEAT_RESTART_TICKS } else { count });
        fire
    }
}

/// The 1/60 s ticks the frame stands for. Under a frame cap it is a whole number of
/// capped frames, as the reference counts them, so pacing jitter does not change the step.
fn frame_ticks(seconds: f32, fps_cap: u32) -> u32 {
    let seconds = match fps_cap {
        0 => seconds,
        cap => (seconds * cap as f32).round().max(1.0) / cap as f32,
    };
    (seconds * 60.0).round().max(1.0) as u32
}

/// The wire displacement of one move. `direction` is x right, y forward, and
/// `forward` the wire heading of the camera in the horizontal plane.
fn displacement(increment: u32, ticks: u32, direction: Vec2, forward: Vec2) -> Vec2 {
    let forward = forward.normalize_or_zero();
    let right = Vec2::new(forward.y, -forward.x);
    (right * direction.x + forward * direction.y)
        * (increment as f32 * ticks as f32 * YALMS_PER_TICK)
}

/// The offset from `origin`, lifted onto the floor, to the point; zero without a
/// point.
pub(crate) fn offset(point: Option<GroundPoint>, origin: Option<WireVec3>) -> WireVec3 {
    match (point, origin) {
        (Some(point), Some(origin)) => WireVec3 {
            x: point.at.x - origin.x,
            y: point.at.y - origin.y,
            z: point.at.z - (origin.z + point.origin_lift),
        },
        _ => WireVec3::default(),
    }
}

/// Where the server holds an actor: the player's own position is the predicted one.
pub(crate) fn actor_pos(snapshot: &kuluu_snapshot::SceneSnapshot, id: u32) -> Option<WireVec3> {
    if Some(id) == snapshot.self_char_id {
        return Some(snapshot.self_pos.pos);
    }
    snapshot.entities.iter().find(|e| e.id == id).map(|e| e.pos)
}

/// Puts `point` on the floor nearest its own height, where the zone has one.
fn snap_to_floor(
    point: WireVec3,
    geom: Option<&kuluu_render::dat_mzb::MzbCollisionGeometry>,
) -> WireVec3 {
    let at = kuluu_render::ffxi_to_bevy(point);
    match geom.and_then(|g| g.ground_nearest(Vec2::new(at.x, at.z), at.y)) {
        Some(floor) => WireVec3 { z: -floor, ..point },
        None => point,
    }
}

pub(crate) fn ground_target_system(
    time: Res<Time>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    catalog: Option<Res<kuluu_render::spell_catalog::OriginalSpellCatalog>>,
    options: Option<Res<ClientOptions>>,
    scene: Res<SceneState>,
    camera: Query<&Transform, With<kuluu_render::OperatorCamera>>,
    geom: Option<Res<kuluu_render::dat_mzb::MzbCollisionGeometry>>,
    graphics: Option<Res<kuluu_render::graphics_settings::GraphicsSettings>>,
    mut mode: ResMut<InputMode>,
    mut repeats: Local<[Repeat; 4]>,
) {
    let ground = match (&*mode, catalog.as_deref()) {
        (InputMode::SubTarget(state), Some(catalog)) => is_ground_spell(state, catalog),
        _ => false,
    };
    if let InputMode::SubTarget(state) = &*mode {
        if state.ground_spell != ground {
            if let InputMode::SubTarget(state) = &mut *mode {
                state.ground_spell = ground;
            }
        }
    }
    let (Some(keys), Some(options), true) = (keys, options, ground) else {
        *repeats = Default::default();
        return;
    };
    let modified = modifier_held(&keys);
    let fps_cap = graphics.as_deref().map_or(0, |g| g.fps_cap);
    let ticks = frame_ticks(time.delta_secs(), fps_cap);
    let mut direction = Vec2::ZERO;
    for ((key, step), repeat) in MOVE_KEYS.into_iter().zip(repeats.iter_mut()) {
        if repeat.step(modified && keys.pressed(key), ticks) {
            direction += step;
        }
    }
    if direction == Vec2::ZERO {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    let InputMode::SubTarget(state) = &mut *mode else {
        return;
    };
    let Some(candidate) = state.candidate else {
        return;
    };
    let Some(from) = GroundPoint::of(state)
        .map(|p| p.at)
        .or_else(|| actor_pos(&scene.snapshot, candidate))
    else {
        return;
    };
    let look = camera.forward();
    let moved = displacement(
        options.subtarget_step(),
        ticks,
        direction,
        Vec2::new(look.x, -look.z),
    );
    let origin_lift = actor_pos(&scene.snapshot, candidate).map_or(0.0, |actor| {
        snap_to_floor(actor, geom.as_deref()).z - actor.z
    });
    let at = snap_to_floor(
        WireVec3 {
            x: from.x + moved.x,
            y: from.y + moved.y,
            z: from.z,
        },
        geom.as_deref(),
    );
    state.ground = Some(GroundPoint {
        seed: candidate,
        at,
        origin_lift,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_at_thirty_frames_moves_increment_times_two_hundredths() {
        assert_eq!(frame_ticks(0.05, 15), 4, "a short frame under the cap");
        let ticks = frame_ticks(1.0 / 30.0, 30);
        for (increment, yalms) in [(1, 0.02), (10, 0.2), (100, 2.0)] {
            let moved = displacement(increment, ticks, Vec2::Y, Vec2::Y);
            assert!((moved.y - yalms).abs() < 1e-5 && moved.x.abs() < 1e-5);
        }
    }

    #[test]
    fn right_is_clockwise_from_the_camera_forward() {
        let moved = displacement(100, 2, Vec2::X, Vec2::Y);
        assert!((moved - Vec2::new(2.0, 0.0)).length() < 1e-5);
        let turned = displacement(100, 2, Vec2::Y, Vec2::X);
        assert!((turned - Vec2::new(2.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn one_second_of_holding_at_thirty_frames_moves_twelve_times() {
        let mut repeat = Repeat::default();
        let fired: Vec<usize> = (0..30).filter(|_| repeat.step(true, 2)).collect();
        assert_eq!(fired, [0, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29]);
        assert!(!repeat.step(false, 2));
        assert!(repeat.step(true, 2));
    }

    #[test]
    fn the_confirm_offset_is_zero_without_a_point_and_relative_with_one() {
        let origin = WireVec3 {
            x: 10.0,
            y: 20.0,
            z: -5.0,
        };
        let point = GroundPoint {
            seed: 1,
            at: WireVec3 {
                x: 12.0,
                y: 19.0,
                z: -6.0,
            },
            origin_lift: -0.25,
        };
        assert_eq!(offset(None, Some(origin)), WireVec3::default());
        assert_eq!(
            offset(Some(point), Some(origin)),
            WireVec3 {
                x: 2.0,
                y: -1.0,
                z: -0.75
            }
        );
    }
}
