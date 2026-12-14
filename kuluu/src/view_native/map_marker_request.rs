//! Asks the server for the map marker registration masks.
//!
//! The reference sends c2s 0x114 on each map change and draws a marker only
//! when its bit is set in the s2c 0x063 type 6 reply
//! (docs/event-map-query-observations.md). The Survival Guide preview is the
//! one Kuluu surface that reads the masks, so it asks when a map marker row
//! first appears.

use bevy::prelude::*;
use kuluu_render::hud::event_map_preview::{EventMapPreview, EventMapPreviewSet};
use kuluu_render::SceneState;
use kuluu_session::state::AgentCommand;

use super::input::CommandTx;

/// Sends the request while a marker row is previewed and no masks have
/// arrived. `asked` keeps it to one request for each open dialog.
pub struct MapMarkerRequestPlugin;

impl Plugin for MapMarkerRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            request_marker_masks
                .after(EventMapPreviewSet)
                .run_if(resource_exists::<EventMapPreview>)
                .run_if(resource_exists::<SceneState>),
        );
    }
}

fn request_marker_masks(
    preview: Res<EventMapPreview>,
    scene: Res<SceneState>,
    tx: Option<Res<CommandTx>>,
    mut asked: Local<bool>,
) {
    if preview.marker().is_none() {
        *asked = false;
        return;
    }
    if *asked || scene.snapshot.map_marker_masks.is_some() {
        return;
    }
    if let Some(tx) = tx {
        if tx.0.try_send(AgentCommand::RequestMapMarkers).is_ok() {
            *asked = true;
        }
    }
}
