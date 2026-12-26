//! Alignment of an actor root to the floor triangle under it.
//!
//! The rule and its numbers are in `docs/corpse-root-tilt-reference-20261222.json`. Vectors are in
//! the reference's guest axes (y down), so up is `-Y`.

use ffxi_dat::cib::MovementType;
use ffxi_dat::skel::{BoundingBox, RIDING_BOX};
use glam::{Mat3, Quat, Vec3};

const UP: Vec3 = Vec3::NEG_Y;
/// The steepest lean the reference follows; a steeper floor normal is turned back to it.
pub const MAX_TILT_DEGREES: f32 = 30.0;
/// The share of the old up vector kept by each frame at [`EASE_FPS`].
const EASE_KEEP: f32 = 0.8125;
const EASE_FPS: f32 = 30.0;
/// Outside these x/z extent ratios the state box is long, and the alignment amount follows how much
/// of the slope lies across the short axis.
const LONG_IN_Z_RATIO: f32 = 0.6;
const LONG_IN_X_RATIO: f32 = 1.4;

const STATUS_ENGAGED: u8 = 1;
/// The chocobo and mount server statuses (`ffxi_proto::decode::animation`).
const STATUSES_RIDING: [u8; 2] = [5, 85];
const STATUSES_DEAD: [u8; 2] = [2, 3];
/// The fishing server statuses: the states of the old minigame, its start, and
/// the states of the present one (`ffxi_proto::decode::animation`).
const STATUSES_FISHING_OLD: std::ops::RangeInclusive<u8> = 38..=43;
const STATUS_FISHING_START_OLD: u8 = 50;
const STATUSES_FISHING: std::ops::RangeInclusive<u8> = 56..=62;

/// Whether an actor with this model and server status follows the floor. Held actors are the
/// caller's to exclude.
pub fn aligns_to_ground(movement: MovementType, server_status: u8) -> bool {
    STATUSES_DEAD.contains(&server_status)
        || matches!(
            movement,
            MovementType::Sliding | MovementType::Large | MovementType::Unknown(_)
        )
}

/// A floor normal nearer to the horizontal than this up component is refused, and the actor keeps
/// the one it has (docs/leg-pair-floor-normal-reference-implement-084c-w690-20261226.json).
const MIN_UP_COMPONENT: f32 = 0.7;

/// Whether the reference's floor-normal setter takes `normal`.
pub fn accepts_floor_normal(normal: Vec3) -> bool {
    normal.y.abs() > MIN_UP_COMPONENT
}

/// The skeleton references of the two leg pairs whose midpoints [`leg_line_normal`] joins.
pub const LEG_PAIRS: [[usize; 2]; 2] = [[10, 11], [8, 9]];
/// The Info footstep size byte of a model that stands on its leg pairs.
const LEG_PAIR_FOOTSTEP_SIZE: u8 = 2;

/// Whether the model takes its floor normal from the ground under its two leg pairs, not from the
/// triangle under its root
/// (docs/leg-pair-floor-normal-reference-implement-084c-w690-20261226.json).
pub fn stands_on_leg_pairs(movement: MovementType, footstep_size: u8) -> bool {
    movement == MovementType::Large && footstep_size == LEG_PAIR_FOOTSTEP_SIZE
}

/// The normal of the line between two floor points: `up` leaned until it is square to the line.
/// The floor across the line does not count. `None` for points one above the other.
pub fn leg_line_normal(from: Vec3, to: Vec3, up: Vec3) -> Option<Vec3> {
    let line = to - from;
    if line.x == 0.0 && line.z == 0.0 {
        return None;
    }
    (up * line.length_squared() - line * line.dot(up)).try_normalize()
}

/// How many skeleton boxes the server status picks from.
pub const STATUS_BOXES: usize = 3;

/// The index of the skeleton box of a server status: 0 idle, 1 engaged, 2 dead.
/// A rider takes [`RIDING_BOX`], as the chase camera does
/// (docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json).
/// The fishing states take box 1: the reference's box table lists them
/// (docs/monster-model-draws-implement-c399-w66-20261224.json), and status 56
/// widened another player's blob about 1.7 times
/// (docs/observation-readings-reference-implement-084c-w468-20261225.json).
pub fn status_box_index(server_status: u8) -> usize {
    match server_status {
        status if STATUSES_DEAD.contains(&status) => 2,
        status if STATUSES_RIDING.contains(&status) => RIDING_BOX,
        STATUS_ENGAGED | STATUS_FISHING_START_OLD => 1,
        status if STATUSES_FISHING_OLD.contains(&status) || STATUSES_FISHING.contains(&status) => 1,
        _ => 0,
    }
}

/// The skeleton box of a server status ([`status_box_index`]).
pub fn status_box(boxes: &[BoundingBox], server_status: u8) -> Option<&BoundingBox> {
    boxes.get(status_box_index(server_status))
}

/// The x extent over the z extent of a state box.
pub fn box_ratio(bounds: &BoundingBox) -> Option<f32> {
    let ratio = (bounds.x_max - bounds.x_min).abs() / (bounds.z_max - bounds.z_min).abs();
    ratio.is_finite().then_some(ratio)
}

/// The floor normal turned back to [`MAX_TILT_DEGREES`] from up, in the same direction.
pub fn clamp_normal(normal: Vec3) -> Vec3 {
    let Some(normal) = normal.try_normalize() else {
        return UP;
    };
    let limit = MAX_TILT_DEGREES.to_radians();
    if normal.dot(UP) >= limit.cos() {
        return normal;
    }
    let across = Vec3::new(normal.x, 0.0, normal.z).normalize_or_zero();
    UP * limit.cos() + across * limit.sin()
}

/// One frame's input of the alignment.
#[derive(Debug, Clone, Copy)]
pub struct GroundTiltInput {
    pub floor_normal: Vec3,
    /// The actor's heading: the turn about the vertical the untilted root has.
    pub yaw: f32,
    /// The uniform model scale of the root.
    pub scale: f32,
    /// [`box_ratio`] of the current state box; a missing box aligns fully.
    pub ratio: Option<f32>,
    pub dt_seconds: f32,
}

/// The eased up vector and alignment amount one actor carries between frames.
#[derive(Debug, Clone, Copy)]
pub struct GroundTilt {
    up: Vec3,
    /// Computed at the end of one frame and used by the next.
    amount: f32,
}

impl Default for GroundTilt {
    fn default() -> Self {
        Self {
            up: UP,
            amount: 0.0,
        }
    }
}

impl GroundTilt {
    pub fn up(&self) -> Vec3 {
        self.up
    }

    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// Advances one frame and returns the rotation to apply under the heading: the tilted root is
    /// `yaw * returned`.
    pub fn advance(&mut self, input: GroundTiltInput) -> Quat {
        let normal = clamp_normal(input.floor_normal);
        let keep = EASE_KEEP.powf(input.dt_seconds.max(0.0) * EASE_FPS);
        let target = (UP * (1.0 - self.amount) + normal * self.amount).normalize_or(UP);
        self.up = (self.up * keep + target * (1.0 - keep)).normalize_or(UP);

        let heading = Quat::from_rotation_y(input.yaw);
        let down = -self.up;
        let across = down
            .cross(heading * Vec3::Z)
            .normalize_or(heading * Vec3::X);
        let along = across.cross(down).normalize_or(heading * Vec3::Z);

        let downslope = normal.cross(UP.cross(normal).normalize_or_zero());
        let downslope = downslope.normalize_or_zero();
        self.amount = match input.ratio {
            Some(ratio) if ratio <= LONG_IN_Z_RATIO => downslope.dot(across * input.scale).abs(),
            Some(ratio) if ratio >= LONG_IN_X_RATIO => downslope.dot(along * input.scale).abs(),
            _ => 1.0,
        };

        heading.inverse() * Quat::from_mat3(&Mat3::from_cols(across, down, along))
    }
}

#[cfg(test)]
mod tests;
