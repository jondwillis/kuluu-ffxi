//! The place and the movement of the roll. Positions use the reference's
//! 640 by 480 space, scaled to the window on each axis.

use bevy::prelude::*;
use ffxi_dat::text_roll::RollLine;
use kuluu_snapshot::EventTextRoll;

pub(super) const SPACE_WIDTH: f32 = 640.0;
pub(super) const SPACE_HEIGHT: f32 = 480.0;
/// The left column of a line.
const TEXT_LEFT: f32 = 310.0;
/// The column a right-aligned line ends at.
pub(super) const TEXT_RIGHT: f32 = 490.0;
/// The width of one space of an indent.
const SPACE_ADVANCE: f32 = 8.0;
pub(super) const LINE_PITCH: u32 = 14;
/// Lines drawn at once, more than the height of the space.
pub(super) const DRAWN_LINES: usize = 37;
/// The left edge of the backdrop until case 0x54 moves it.
const BACKDROP_LEFT: f32 = 294.0;

/// The last line of the started roll has left the screen. The host answers the
/// event's wait with it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventTextRollEnded;

/// The roll on the screen.
#[derive(Resource, Default)]
pub(super) struct TextRollRun {
    text_id: Option<u16>,
    pub(super) lines: Vec<RollLine>,
    /// The seconds since the movement started; `None` before it.
    elapsed: Option<f32>,
    reported: bool,
}

impl TextRollRun {
    /// Follow the snapshot's roll over `delta` seconds. `load` reads the lines
    /// of a text id. Returns true once, when the movement ends.
    pub(super) fn advance(
        &mut self,
        roll: Option<EventTextRoll>,
        delta: f32,
        load: impl FnOnce(u16) -> Vec<RollLine>,
    ) -> bool {
        let Some(roll) = roll else {
            *self = Self::default();
            return false;
        };
        if self.text_id != Some(roll.text_id) {
            *self = Self {
                text_id: Some(roll.text_id),
                lines: load(roll.text_id),
                ..Self::default()
            };
        }
        let Some(seconds) = roll.seconds else {
            self.elapsed = None;
            self.reported = false;
            return false;
        };
        let elapsed = self.elapsed.map_or(0.0, |elapsed| elapsed + delta);
        self.elapsed = Some(elapsed);
        let ends = !self.reported && elapsed >= seconds as f32;
        self.reported |= ends;
        ends
    }

    /// The whole units the text has moved up, or `None` once no line remains.
    /// The whole text passes in `seconds`, whatever its length.
    pub(super) fn offset(&self, seconds: Option<u32>) -> Option<u32> {
        let total = self.lines.len() as u32 * LINE_PITCH;
        let (Some(elapsed), Some(seconds)) = (self.elapsed, seconds) else {
            return (total > 0).then_some(0);
        };
        if elapsed >= seconds as f32 {
            return None;
        }
        Some((f64::from(elapsed) / f64::from(seconds) * f64::from(total)) as u32)
    }
}

/// The left edge of a line in the 640 wide space, after its leading spaces.
pub(super) fn indented_left(text: &str) -> f32 {
    let spaces = text.len() - text.trim_start_matches(' ').len();
    TEXT_LEFT + spaces as f32 * SPACE_ADVANCE
}

/// The backdrop as percent of the window: left, top, right and bottom.
pub(super) fn backdrop_percent(rect: Option<[i32; 4]>) -> [f32; 4] {
    let Some([left, top, right, bottom]) = rect else {
        return [BACKDROP_LEFT / SPACE_WIDTH * 100.0, 0.0, 100.0, 100.0];
    };
    let edge = |value: i32, otherwise: f32| {
        if value <= 0 {
            otherwise
        } else {
            value as f32
        }
    };
    // A top at the screen edge also takes the full height.
    let bottom = if top <= 0 { 100.0 } else { bottom as f32 };
    [edge(left, 0.0), edge(top, 0.0), edge(right, 100.0), bottom]
}

/// The backdrop colour, opaque black until case 0x55 sets one; `None` draws none.
pub(super) fn backdrop_color(argb: Option<u32>) -> Option<Color> {
    let Some(argb) = argb else {
        return Some(Color::BLACK);
    };
    let [a, r, g, b] = argb.to_be_bytes();
    (argb != 0).then(|| Color::srgba_u8(r, g, b, a))
}
