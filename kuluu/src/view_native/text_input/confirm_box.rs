//! How the arrows move the cursor of a two-choice box. The pinned client reads the next choice
//! for each direction from the box's menu record, so the record's shape is the whole rule. Rows
//! count from 0, the top or left choice.

use super::*;

/// The shape of a two-choice box, as its menu record links it (game 30261102_0,
/// `ROM/119/51.DAT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConfirmShape {
    /// Up and Down wrap between the choices; Left and Right do nothing (`shopbuy`, `shopsell`,
    /// `resynus`, `mp_dead`).
    Stacked,
    /// Up stops at the top choice and Down at the bottom one (`evitem01`).
    StackedToEnds,
    /// Left and Right wrap between the choices; Up and Down do nothing (`comyn`).
    SideBySide,
}

impl ConfirmShape {
    /// The row after one arrow. `vertical` tells Up and Down from Left and Right; `forward` is
    /// Down or Right.
    pub(super) fn step(self, row: usize, vertical: bool, forward: bool) -> usize {
        let along = vertical != (self == Self::SideBySide);
        match self {
            _ if !along => row,
            Self::StackedToEnds => usize::from(forward),
            Self::Stacked | Self::SideBySide => 1 - row.min(1),
        }
    }

    /// The row after `key`; the same row when `key` is not an arrow.
    pub(super) fn after_key(self, row: usize, bindings: &Bindings, key: &Key) -> usize {
        arrow(bindings, key).map_or(row, |(vertical, forward)| self.step(row, vertical, forward))
    }

    /// [`Self::after_key`] for a Yes over or before No.
    pub(super) fn yes_after_key(self, yes: bool, bindings: &Bindings, key: &Key) -> bool {
        self.after_key(usize::from(!yes), bindings, key) == 0
    }
}

/// `(vertical, forward)` for an arrow, the arguments of [`ConfirmShape::step`].
pub(super) fn arrow(bindings: &Bindings, key: &Key) -> Option<(bool, bool)> {
    [
        (Action::NavUp, (true, false)),
        (Action::NavDown, (true, true)),
        (Action::NavLeft, (false, false)),
        (Action::NavRight, (false, true)),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, arrow)| arrow)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARROWS: [Key; 4] = [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
    ];

    fn rows_from(shape: ConfirmShape, row: usize) -> [usize; 4] {
        let bindings = Bindings::default();
        ARROWS.map(|key| shape.after_key(row, &bindings, &key))
    }

    #[test]
    fn each_shape_moves_along_its_own_axis_only() {
        assert_eq!(rows_from(ConfirmShape::Stacked, 0), [1, 1, 0, 0]);
        assert_eq!(rows_from(ConfirmShape::Stacked, 1), [0, 0, 1, 1]);
        assert_eq!(rows_from(ConfirmShape::SideBySide, 0), [0, 0, 1, 1]);
        assert_eq!(rows_from(ConfirmShape::SideBySide, 1), [1, 1, 0, 0]);
        assert_eq!(rows_from(ConfirmShape::StackedToEnds, 0), [0, 1, 0, 0]);
        assert_eq!(rows_from(ConfirmShape::StackedToEnds, 1), [0, 1, 1, 1]);
    }
}
