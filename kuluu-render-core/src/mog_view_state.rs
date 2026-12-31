//! Whether the Mog House Layout view is open, read by the target ring, the target cursor and the
//! target panel without depending on the camera that draws the view.

use bevy::prelude::*;

/// The views of the Layout, in the order the view key steps through them
/// (docs/mog-house-layout-view-paired-implement-d433-w9-20261225.json).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LayoutViewMode {
    /// Straight down on the selection, north at the top of the frame.
    #[default]
    TopDown,
    /// Tilted, from south of the selection, looking north.
    FromSouth,
    /// Tilted, from north of the selection, looking south.
    FromNorth,
}

impl LayoutViewMode {
    /// The view one press of the view key opens.
    pub fn next(self) -> Self {
        match self {
            Self::TopDown => Self::FromSouth,
            Self::FromSouth => Self::FromNorth,
            Self::FromNorth => Self::TopDown,
        }
    }

    /// The world step, (east, north), of an arrow given as it points on the
    /// screen. The view from the north has south at the top of the frame.
    pub fn screen_arrow(self, right: i8, up: i8) -> (i8, i8) {
        match self {
            Self::TopDown | Self::FromSouth => (right, up),
            Self::FromNorth => (-right, -up),
        }
    }
}

/// How the arrows move a carried furnishing, set by `/layoutctrl`
/// (docs/charts/config-options-without-effect.md#layout-control-type-2).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LayoutControl {
    /// By the screen: they turn round while the eye is north of the target.
    #[default]
    Screen,
    /// By the room, from every view.
    Room,
}

/// Whether the Layout view is open this frame, the point it looks at and the
/// view it is in.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct MogLayoutView {
    pub active: bool,
    /// Offset from the room centre of the selected furnishing or the cursor,
    /// held inside the room across the floor; `y` is its height. The cursor's
    /// owner writes it.
    pub centre: Vec3,
    /// Stays through leaving and re-entering Layout, until the zone changes.
    pub mode: LayoutViewMode,
    /// Whether the room is the second floor, whose view stands higher.
    pub upper_floor: bool,
    /// Where the cursor mark stands in this view, if it draws one.
    pub cursor_mark: Option<Vec3>,
    /// The eye shown is not south of the point it looks at. The view's owner
    /// writes it each frame, so it follows the ease.
    pub eye_north: bool,
}

impl MogLayoutView {
    /// The world step, (east, north), of a placement arrow given as it points
    /// on the screen. The reference reverses both axes while the eye on screen
    /// is not south of its target (`FFXiMain.dll` 30261102_0 VA 0x101CE630).
    /// `/layoutctrl type2` keeps them unreversed (static reading, not observed).
    pub fn placement_arrow(self, control: LayoutControl, right: i8, up: i8) -> (i8, i8) {
        if self.eye_north && control == LayoutControl::Screen {
            (-right, -up)
        } else {
            (right, up)
        }
    }

    /// Whether the view hides the placements that stand between a view from
    /// above and the floor. Only the top-down view does (static reading
    /// recorded with docs/mog-house-layout-view-paired-implement-d433-w9-20261225.json).
    /// The tilted views showing them was not
    /// confirmed in a live frame.
    pub fn hides_roof(&self) -> bool {
        self.active && self.mode == LayoutViewMode::TopDown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_key_cycles_three_views() {
        let mut mode = LayoutViewMode::default();
        for want in [
            LayoutViewMode::FromSouth,
            LayoutViewMode::FromNorth,
            LayoutViewMode::TopDown,
        ] {
            mode = mode.next();
            assert_eq!(mode, want);
        }
    }

    #[test]
    fn arrows_reverse_only_in_the_view_from_the_north() {
        assert_eq!(LayoutViewMode::TopDown.screen_arrow(1, 0), (1, 0));
        assert_eq!(LayoutViewMode::FromSouth.screen_arrow(0, 1), (0, 1));
        assert_eq!(LayoutViewMode::FromNorth.screen_arrow(1, 0), (-1, 0));
        assert_eq!(LayoutViewMode::FromNorth.screen_arrow(0, -1), (0, 1));
    }

    #[test]
    fn placement_arrows_follow_the_shown_eye() {
        let south = MogLayoutView::default();
        let north = MogLayoutView {
            eye_north: true,
            ..Default::default()
        };
        for arrow in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
            for control in [LayoutControl::Screen, LayoutControl::Room] {
                assert_eq!(south.placement_arrow(control, arrow.0, arrow.1), arrow);
            }
            assert_eq!(
                north.placement_arrow(LayoutControl::Screen, arrow.0, arrow.1),
                (-arrow.0, -arrow.1)
            );
            assert_eq!(
                north.placement_arrow(LayoutControl::Room, arrow.0, arrow.1),
                arrow
            );
        }
    }

    #[test]
    fn only_the_open_top_down_view_hides_the_roof() {
        let mut view = MogLayoutView {
            active: true,
            ..Default::default()
        };
        assert!(view.hides_roof());
        for mode in [LayoutViewMode::FromSouth, LayoutViewMode::FromNorth] {
            view.mode = mode;
            assert!(!view.hides_roof());
        }
        view = MogLayoutView::default();
        assert!(!view.hides_roof());
    }
}
