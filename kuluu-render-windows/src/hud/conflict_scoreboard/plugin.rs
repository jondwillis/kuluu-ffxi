use bevy::prelude::*;

use super::view;

/// The Ballista and Brenner scoreboard. Omitting it leaves the Scout line, the
/// chat tokens and every other HUD surface unchanged.
pub struct ConflictScoreboardPlugin;

impl Plugin for ConflictScoreboardPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, view::sync_scoreboard);
    }
}
