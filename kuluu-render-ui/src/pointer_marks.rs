//! Markers that the game pointer sprite reads from the HUD without depending on any window.

use bevy::prelude::*;

/// The thumb of a list scrollbar. The pointer sprite shows an up/down double arrow over it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ScrollGrip;

/// The thumb is a few points wide, so its hit area reaches this far past each side.
pub const GRIP_HIT_MARGIN: f32 = 4.0;

/// Whether the logical `pointer` position is on a drawn scroll grip.
pub fn over_scroll_grip(
    pointer: Vec2,
    node: &ComputedNode,
    at: &UiGlobalTransform,
    visible: &InheritedVisibility,
) -> bool {
    let scale = node.inverse_scale_factor();
    let half = node.size() * scale / 2.0;
    let offset = (pointer - at.translation * scale).abs();
    visible.get() && half.y > 0.0 && offset.x <= half.x + GRIP_HIT_MARGIN && offset.y <= half.y
}

/// The cursor graphic that marks the focused menu row. Its parent chain is the row's pointer
/// anchor, then the row's cell. The sprite glides to that cell after a focus change.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FocusedRowPointer;

/// The focused row of a paged list, which has no pointer anchor of its own. The sprite glides to
/// it as to a [`FocusedRowPointer`]'s cell.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FocusedRowCell;
