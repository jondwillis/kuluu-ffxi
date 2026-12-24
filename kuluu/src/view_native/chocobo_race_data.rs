//! The chocobo race data provider: the store that s2c 0x069 fills and the race
//! scene reads. A composition without this plugin drops the packet, and event
//! scripts read 0.

use bevy::prelude::*;

#[derive(Resource, Default)]
pub(super) struct ChocoboRaceDataStore(pub(super) ffxi_vocab::chocobo_race_data::ChocoboRaceData);

pub(super) struct ChocoboRaceDataPlugin;

impl Plugin for ChocoboRaceDataPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ChocoboRaceDataStore>();
    }
}
