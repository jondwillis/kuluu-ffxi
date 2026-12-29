//! The row budget of a list window in the left stack. The window grows down
//! from the top row, and the chat log and the window's card stand under it, so
//! in a short window (a small window or a large UI Scale) the list draws fewer
//! rows. The budget comes from the laid-out nodes, so the viewport height, the
//! UI Scale, the log height and the card height all count.
//!
//! An owner puts [`RowBudget`] on its window node, draws and pages
//! [`RowBudget::visible`] rows, and marks its card with [`BudgetCard`]. The
//! chat log carries [`ListFloor`].

use bevy::prelude::*;

use crate::ui_style::pt;

/// The points kept between a window or its card and the chat log.
pub const FLOOR_GAP_PT: f32 = 10.0;

/// Marks the surface that list windows stop above: the chat log.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ListFloor;

/// Marks a card that stands on the chat log under a budgeted list. A card too
/// tall to leave room for one row is cut at its foot.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct BudgetCard;

/// Marks a child of a budgeted window that is not a row, such as a header. The
/// value is its vertical margins in points.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct BudgetFixed(pub f32);

/// The row budget of the list window it is on.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RowBudget {
    /// Rows of a full page.
    full: usize,
    /// Points from one row's top to the next row's top.
    pitch: f32,
    visible: usize,
    height: f32,
}

impl RowBudget {
    pub fn new(full: usize, pitch: f32) -> Self {
        Self {
            full,
            pitch,
            visible: full,
            height: f32::INFINITY,
        }
    }

    /// Rows the window draws and pages by.
    pub fn visible(&self) -> usize {
        self.visible
    }

    /// The points from the window's top to the log or its card. `None` until
    /// a layout measured it.
    pub fn room(&self) -> Option<f32> {
        self.height.is_finite().then_some(self.height)
    }

    /// The tallest the window may stand, for one that holds a set height.
    /// [`Val::Auto`] until a layout measured it.
    pub fn max_height(&self) -> Val {
        if self.height.is_finite() {
            pt(self.height)
        } else {
            Val::Auto
        }
    }
}

/// The room a list and its card share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowFit {
    /// Whole rows the list draws, at least one and at most a full page.
    pub rows: usize,
    /// The tallest the card may stand and still leave one row.
    pub card_room: f32,
    /// The tallest the list may stand above the card.
    pub height: f32,
}

/// Shares the points between a window's `top` and the `floor` between a card
/// of `card` points and a list of `chrome` points around rows of `pitch`.
pub fn fit_rows(top: f32, floor: f32, card: f32, chrome: f32, pitch: f32, full: usize) -> RowFit {
    let card_room = (floor - top - chrome - pitch).max(0.0);
    let height = floor - card.min(card_room) - top;
    let rows = ((height - chrome) / pitch + 0.01).floor().max(1.0) as usize;
    RowFit {
        rows: rows.min(full),
        card_room,
        height: height.max(0.0),
    }
}

/// The top edge of a laid-out node, in points.
pub fn top_of(node: &ComputedNode, at: &UiGlobalTransform) -> f32 {
    (at.translation.y - node.size().y / 2.0) * node.inverse_scale_factor()
}

/// Sets each open window's [`RowBudget`] and caps its card. It reads the last
/// layout, so a new height settles one frame later.
pub(crate) fn fit_row_budgets(
    floors: Query<(&ComputedNode, &UiGlobalTransform), With<ListFloor>>,
    mut cards: Query<(&mut Node, &ComputedNode), (With<BudgetCard>, Without<RowBudget>)>,
    mut windows: Query<(
        &mut RowBudget,
        &Node,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&Children>,
    )>,
    fixed: Query<(&BudgetFixed, &ComputedNode)>,
) {
    let Some(floor) = floors
        .iter()
        .filter(|(computed, _)| !computed.is_empty())
        .map(|(computed, at)| top_of(computed, at) - FLOOR_GAP_PT)
        .reduce(f32::min)
    else {
        return;
    };
    let card = cards
        .iter()
        .filter(|(node, _)| node.display != Display::None)
        .map(|(_, computed)| computed.size().y * computed.inverse_scale_factor())
        .fold(0.0, f32::max);
    let mut card_room = None;
    for (mut budget, node, computed, at, children) in &mut windows {
        if node.display == Display::None {
            if budget.visible != budget.full {
                budget.visible = budget.full;
            }
            continue;
        }
        if computed.is_empty() {
            continue;
        }
        let insets = computed.padding.min_inset.y
            + computed.padding.max_inset.y
            + computed.border.min_inset.y
            + computed.border.max_inset.y;
        let fixed: f32 = children
            .into_iter()
            .flat_map(|children| children.iter())
            .filter_map(|child| fixed.get(child).ok())
            .map(|(margin, child)| child.size().y * child.inverse_scale_factor() + margin.0)
            .sum();
        let fit = fit_rows(
            top_of(computed, at),
            floor,
            card,
            insets * computed.inverse_scale_factor() + fixed,
            budget.pitch,
            budget.full,
        );
        if budget.visible != fit.rows {
            budget.visible = fit.rows;
        }
        if budget.height != fit.height {
            budget.height = fit.height;
        }
        card_room = Some(fit.card_room);
    }
    let Some(card_room) = card_room else {
        return;
    };
    for (mut node, computed) in &mut cards {
        let drawn = computed.size().y * computed.inverse_scale_factor();
        cap_card(&mut node, drawn, card_room);
    }
}

/// Holds a card to `room` points and clips it while it is cut.
pub fn cap_card(node: &mut Mut<Node>, drawn: f32, room: f32) {
    let want = pt(room);
    if node.max_height != want {
        node.max_height = want;
    }
    let overflow = if drawn > 0.0 && drawn >= room - 0.5 {
        Overflow::clip_y()
    } else {
        Overflow::visible()
    };
    if node.overflow != overflow {
        node.overflow = overflow;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_space_draws_fewer_whole_rows() {
        assert_eq!(fit_rows(0.0, 500.0, 0.0, 10.0, 18.0, 10).rows, 10);
        assert_eq!(fit_rows(0.0, 100.0, 0.0, 10.0, 18.0, 10).rows, 5);
        assert_eq!(fit_rows(0.0, 100.0, 36.0, 10.0, 18.0, 10).rows, 3);
    }

    #[test]
    fn a_tall_card_leaves_one_row() {
        let fit = fit_rows(0.0, 100.0, 500.0, 10.0, 18.0, 10);
        assert_eq!(
            fit,
            RowFit {
                rows: 1,
                card_room: 72.0,
                height: 28.0
            }
        );
        assert_eq!(fit_rows(0.0, 5.0, 500.0, 10.0, 18.0, 10).rows, 1);
    }
}
