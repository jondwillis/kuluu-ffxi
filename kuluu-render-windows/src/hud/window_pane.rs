//! The panes that take the keys when the pointer enters them
//! (docs/charts/input-window-pointer.md#windows-with-panes).

use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;

/// One pane of a window with two panes. The input side knows which pane has the keys, and sends
/// the window key when the pointer enters the other one.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPane {
    ItemList,
    ItemOptions,
    StorageList,
    StorageOptions,
    MacroGrid,
    MacroGridOptions,
    MacroLines,
    MacroLineOptions,
    EmoteList,
    EmoteOptions,
    EquipmentGrid,
    EquipmentItems,
    TradeOffer,
    TradePartner,
    SynthesisHistory,
    SynthesisOptions,
    /// A pane without the keys, in a window that is drawn anew when the keys move.
    Waiting,
}

/// A control of a macro window, with its place in the pane. The pointer on it takes the pane's
/// cursor, and a release on it is Enter.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(bevy::picking::hover::Hovered)]
pub enum MacroControl {
    Button(usize),
    ButtonOption(usize),
    Field(usize),
    LineOption(usize),
}

/// Whether the drawn pane holds `at`, in logical points.
pub fn pane_holds(
    at: Vec2,
    node: &ComputedNode,
    place: &UiGlobalTransform,
    visible: &InheritedVisibility,
) -> bool {
    let scale = node.inverse_scale_factor();
    visible.get()
        && !node.is_empty()
        && Rect::from_center_size(place.translation * scale, node.size() * scale).contains(at)
}

/// Marks a pane of a redrawn window that does not have the keys.
pub(crate) fn mark_waiting(pane: &mut EntityCommands, waiting: bool) {
    if waiting {
        pane.insert(WindowPane::Waiting);
    }
}
