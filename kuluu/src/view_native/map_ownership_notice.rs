//! Tells the player when the Map window opens without the zone's map.
//!
//! The reference prints `You do not possess a map of <zone>.` as the window
//! opens on a zone whose map key item the player lacks, and draws a NO MAP
//! parchment (docs/map-ownership-observations.md). The ownership itself is
//! `kuluu_render::minimap::retail::MapOwnership`; this plugin only words it.

use bevy::prelude::*;
use ffxi_dat::xistring::format_text;
use kuluu_render::hud::event_map_preview::{EventMapPreview, EventMapPreviewSet};
use kuluu_render::hud::map_screen::{map_open, MapScreenState};
use kuluu_render::hud::zone_flash::ZoneNameResolver;
use kuluu_render::input_mode::InputMode;
use kuluu_render::minimap::retail::{MapOwnership, MapOwnershipSet};
use kuluu_render::SceneState;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{CommandFeedback, MessageResource};

/// The chat mode the reference prints the no-map line in
/// (docs/map-ownership-observations.md; yellow in the Home Point preview,
/// docs/home-point-travel-paired-observations-c262-w48-20261213.json).
const NO_MAP_LOG_MODE: u8 = 121;

/// Emits the no-map line on the frame the zone map opens without its key item.
fn announce_missing_map(
    mode: Res<InputMode>,
    ownership: Res<MapOwnership>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    resolver: Option<Res<ZoneNameResolver>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    let opened = open && !*was_open;
    *was_open = open;
    if !(opened && ownership.no_map && !map_state.event_view) {
        return;
    }
    let name = scene_state
        .snapshot
        .zone_id
        .zip(resolver)
        .and_then(|(zone, resolver)| (resolver.0)(zone))
        .map(|name| name.replace('_', " "));
    feedback.write(CommandFeedbackEmitted(CommandFeedback::GameMessageInMode {
        log_mode: NO_MAP_LOG_MODE,
        resource: MessageResource::Formats,
        index: format_text::NO_MAP_LINE as u16,
        target_name: name,
    }));
}

/// Emits the no-map line for each Home Point style preview the player lacks
/// the map of. The preview owner publishes the refusal; this words it.
fn announce_refused_preview(
    preview: Res<EventMapPreview>,
    resolver: Option<Res<ZoneNameResolver>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut announced: Local<u32>,
) {
    let request = preview.denied().map_or(0, |denied| denied.request);
    if request == *announced {
        return;
    }
    *announced = request;
    let Some(denied) = preview.denied() else {
        return;
    };
    let name = resolver
        .and_then(|resolver| (resolver.0)(denied.zone))
        .map(|name| name.replace('_', " "));
    feedback.write(CommandFeedbackEmitted(CommandFeedback::GameMessageInMode {
        log_mode: NO_MAP_LOG_MODE,
        resource: MessageResource::Formats,
        index: format_text::NO_MAP_LINE as u16,
        target_name: name,
    }));
}

/// Owns the no-map line. Without it the Map window still shows its parchment.
pub struct MapOwnershipNoticePlugin;

impl Plugin for MapOwnershipNoticePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            announce_missing_map
                .after(MapOwnershipSet)
                .before(CommandFeedbackSet)
                .run_if(resource_exists::<MapOwnership>)
                .run_if(resource_exists::<MapScreenState>)
                .run_if(resource_exists::<SceneState>),
        )
        .add_systems(
            Update,
            announce_refused_preview
                .after(EventMapPreviewSet)
                .before(CommandFeedbackSet)
                .run_if(resource_exists::<EventMapPreview>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::{MenuKind, MenuStack};

    fn app(no_map: bool) -> App {
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .insert_resource(InputMode::default())
            .insert_resource(MapOwnership {
                key_item: Some(402),
                no_map,
            })
            .init_resource::<MapScreenState>()
            .insert_resource(SceneState::default())
            .insert_resource(ZoneNameResolver::new(|_: u16| Some("Garlaige_Citadel")))
            .add_plugins(MapOwnershipNoticePlugin);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(200);
        app
    }

    fn open_map(app: &mut App) {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    fn emitted(app: &mut App) -> Vec<CommandFeedback> {
        let mut messages = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>();
        messages.drain().map(|m| m.0).collect()
    }

    #[test]
    fn opening_the_map_without_its_key_item_names_the_zone_once() {
        let mut app = app(true);
        app.update();
        assert!(emitted(&mut app).is_empty(), "map closed");
        open_map(&mut app);
        app.update();
        assert_eq!(
            emitted(&mut app),
            [CommandFeedback::GameMessageInMode {
                log_mode: 121,
                resource: MessageResource::Formats,
                index: 7,
                target_name: Some("Garlaige Citadel".into()),
            }]
        );
        app.update();
        assert!(emitted(&mut app).is_empty(), "no repeat while open");
    }

    #[test]
    fn opening_the_map_with_its_key_item_says_nothing() {
        let mut app = app(false);
        open_map(&mut app);
        app.update();
        assert!(emitted(&mut app).is_empty());
    }

    #[test]
    fn an_event_map_says_nothing() {
        let mut app = app(true);
        app.world_mut().resource_mut::<MapScreenState>().event_view = true;
        open_map(&mut app);
        app.update();
        assert!(emitted(&mut app).is_empty());
    }

    #[test]
    fn a_refused_preview_names_its_zone_once_per_request() {
        let mut app = app(false);
        app.init_resource::<EventMapPreview>();
        app.update();
        assert!(emitted(&mut app).is_empty());
        app.world_mut()
            .resource_mut::<EventMapPreview>()
            .refuse(235, Some(402));
        app.update();
        let lines = emitted(&mut app);
        assert_eq!(lines.len(), 1);
        app.update();
        assert!(emitted(&mut app).is_empty(), "no repeat for one request");
    }
}
