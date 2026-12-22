//! The held party member's name and status icons at the lower left.
//!
//! Selecting a member of the own party draws its name in small text beside the
//! compass and clock, with its status icons under it. The focus target holds
//! the panel ahead of the target and draws its name in angle brackets, and the
//! party member picker of Chg. Leader and Rmv. Member holds it ahead of both
//! (docs/focustarget-label-paired-observations-20261201.json,
//! docs/party-menu-observations.json `member_picker`). The player, a Trust, a
//! member of another party of the alliance and a member in another zone draw
//! nothing, and Config > Misc. 3 Party Icon Display OFF hides the whole panel,
//! the focus name included
//! (docs/party-two-client-paired-observations-20261201.json
//! `party_icon_display_peer_panel`). The icons carry no countdown.

mod model;
mod plugin;
mod view;

#[cfg(test)]
mod tests;

pub use model::{panel_model, PanelFocus, PanelModel, PartyIconDisplay};
pub use plugin::{SelectedPartyIconsPlugin, SelectedPartyIconsSet};
