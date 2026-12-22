//! Asks the server for the map marker registration masks.
//!
//! The reference sends c2s 0x114 once for each Full Map open
//! (docs/map-teleport-markers-paired-observations-survey-7861-w2-20261213.json)
//! and reads the s2c 0x063 type 6 reply
//! (docs/event-map-query-observations.md). The Survival Guide preview also
//! reads the masks, so it asks when a map marker row first appears.

use bevy::prelude::*;
use kuluu_render::hud::event_map_preview::{EventMapPreview, EventMapPreviewSet};
use kuluu_render::hud::map_screen::{map_open, MapScreenState};
use kuluu_render::{InputMode, SceneState};
use kuluu_session::state::AgentCommand;

use super::input::CommandTx;

/// Sends the request on each Full Map open, and while a marker row is
/// previewed and no masks have arrived. `asked` keeps the preview to one
/// request for each open dialog.
pub struct MapMarkerRequestPlugin;

impl Plugin for MapMarkerRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            request_on_map_open
                .run_if(resource_exists::<InputMode>)
                .run_if(resource_exists::<MapScreenState>),
        )
        .add_systems(
            Update,
            request_marker_masks
                .after(EventMapPreviewSet)
                .run_if(resource_exists::<EventMapPreview>)
                .run_if(resource_exists::<SceneState>),
        );
    }
}

/// A map that an event script opens is not a player open, and a route chart
/// draws no markers.
fn request_on_map_open(
    mode: Res<InputMode>,
    state: Res<MapScreenState>,
    tx: Option<Res<CommandTx>>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode) && !state.event_view && !state.route_chart;
    if open && !*was_open {
        if let Some(tx) = tx {
            if tx.0.try_send(AgentCommand::RequestMapMarkers).is_err() {
                return;
            }
        }
    }
    *was_open = open;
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

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::{MenuKind, MenuStack};

    fn open(app: &mut App) {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();
    }

    #[test]
    fn each_player_open_asks_once_and_an_event_map_does_not() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.insert_resource(CommandTx(tx))
            .insert_resource(InputMode::World)
            .init_resource::<MapScreenState>()
            .add_plugins(MapMarkerRequestPlugin);
        app.update();
        for _ in 0..2 {
            open(&mut app);
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::RequestMapMarkers)));
            assert!(rx.try_recv().is_err());
            app.insert_resource(InputMode::World);
            app.update();
        }
        app.world_mut().resource_mut::<MapScreenState>().event_view = true;
        open(&mut app);
        assert!(rx.try_recv().is_err());
    }
}
