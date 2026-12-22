//! Markers that the game pointer sprite reads from the HUD without depending on any window.

use bevy::prelude::*;

/// The thumb of a list scrollbar. The pointer sprite shows an up/down double arrow over it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ScrollGrip;

/// The cursor graphic that marks the focused menu row. Its parent chain is the row's pointer
/// anchor, then the row's cell. The sprite glides to that cell after a focus change.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FocusedRowPointer;

/// The focused row of a paged list, which has no pointer anchor of its own. The sprite glides to
/// it as to a [`FocusedRowPointer`]'s cell.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FocusedRowCell;
