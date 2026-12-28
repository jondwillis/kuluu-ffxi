//! Tells the player when the Map window opens without the zone's map.
//!
//! The reference prints `You do not possess a map of <zone>.` as the window
//! opens on a zone whose map key item the player lacks, and draws a NO MAP
//! parchment (docs/map-ownership-observations.md). The ownership itself is
//! `kuluu_render::minimap::retail::MapOwnership`; this plugin only words it.
//!
//! An event that loads a zone's map the player lacks prints `There is no map
//! for this area.` (docs/event-map-slot-reset-static-research-implement-084c-w51-20261224.json).

use bevy::prelude::*;
use ffxi_dat::main_dll::ZoneMapRecord;
use ffxi_dat::xistring::{format_text, refusal_text};
use kuluu_render::hud::event_map_preview::{DenyReason, EventMapPreview, EventMapPreviewSet};
use kuluu_render::hud::map_screen::{map_open, MapScreenState};
use kuluu_render::hud::zone_flash::ZoneNameResolver;
use kuluu_render::input_mode::InputMode;
use kuluu_render::minimap::retail::{
    MapCalibration, MapOwnership, MapOwnershipSet, MinimapDatRoot,
};
use kuluu_render::{EventLog, SceneState};
use kuluu_snapshot::ViewerEvent;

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

/// Emits the refusal line for each Home Point style preview that draws no map.
/// The preview owner publishes the refusal; this words it. The reference does
/// not repeat the no-map line while it is the last one printed: the same line
/// shows once for five cursor moves over Reisenjima rows of one zone. The
/// area refusal repeats on every move
/// (docs/transport-paired-observations-implement-3471-w222-20261221.json).
fn announce_refused_preview(
    preview: Res<EventMapPreview>,
    resolver: Option<Res<ZoneNameResolver>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut announced: Local<u32>,
    mut last_no_map_zone: Local<Option<u16>>,
) {
    let request = preview.denied().map_or(0, |denied| denied.request);
    if request == *announced {
        return;
    }
    *announced = request;
    let Some(denied) = preview.denied() else {
        *last_no_map_zone = None;
        return;
    };
    if denied.reason == DenyReason::NoAreaMap {
        *last_no_map_zone = None;
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Refusals,
            refusal_text::NO_MAP_FOR_AREA as u16,
        )));
        return;
    }
    if last_no_map_zone.replace(denied.zone) == Some(denied.zone) {
        return;
    }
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

/// How many of the events from `cursor` on load a map the player lacks: 0x89
/// (`MapOpen`, which names no submap) and 0xA8 (`MapPageLoaded`). A zone
/// without a map row has no map to own.
fn unowned_event_maps(
    events: &EventLog,
    cursor: &mut u64,
    owned_key_items: &[u16],
    mut record: impl FnMut(u16) -> Option<ZoneMapRecord>,
) -> usize {
    let total = events.pushed_total;
    let first_global = total - events.recent.len() as u64;
    let lacked = events
        .recent
        .iter()
        .skip((*cursor).saturating_sub(first_global) as usize)
        .filter(|event| match event {
            ViewerEvent::MapOpen { map_id, .. } | ViewerEvent::MapPageLoaded { map_id } => {
                record(*map_id)
                    .is_none_or(|row| MapOwnership::of(Some(&row), owned_key_items).no_map)
            }
            _ => false,
        })
        .count();
    *cursor = total;
    lacked
}

/// Emits the line for each event map load the player cannot show.
fn announce_unowned_event_map(
    events: Res<EventLog>,
    scene_state: Res<SceneState>,
    root: Res<MinimapDatRoot>,
    mut calibration: ResMut<MapCalibration>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut cursor: Local<u64>,
) {
    // Without an install there is no map table to judge ownership from.
    if root.0.is_none() {
        return;
    }
    let lacked = unowned_event_maps(
        &events,
        &mut cursor,
        &scene_state.snapshot.key_items,
        |zone| calibration.event_record(&root, zone, 0).map(|(_, row)| row),
    );
    for _ in 0..lacked {
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Refusals,
            refusal_text::NO_MAP_FOR_AREA as u16,
        )));
    }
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
            announce_unowned_event_map
                .before(CommandFeedbackSet)
                .run_if(resource_exists::<EventLog>)
                .run_if(resource_exists::<SceneState>)
                .run_if(resource_exists::<MinimapDatRoot>)
                .run_if(resource_exists::<MapCalibration>),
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
    fn an_event_that_loads_an_unowned_map_counts_once_per_load() {
        let row = |zone| ZoneMapRecord {
            area_index: 0,
            zone_id: zone,
            sub_zone_id: 0,
            file_id: 5481,
            key_item: Some(402),
            size: 640,
            x_offset: -272,
            y_offset: -208,
        };
        let mut events = EventLog::default();
        events.push(ViewerEvent::MapPageLoaded { map_id: 102 });
        events.push(ViewerEvent::MapOpen {
            map_id: 0,
            tutorial: false,
        });
        events.push(ViewerEvent::MapClosed);
        // Zone 0 has no map row.
        let record = |zone: u16| (zone != 0).then(|| row(zone));

        let mut cursor = 0;
        assert_eq!(unowned_event_maps(&events, &mut cursor, &[], record), 2);
        assert_eq!(unowned_event_maps(&events, &mut cursor, &[], record), 0);
        let mut cursor = 0;
        assert_eq!(unowned_event_maps(&events, &mut cursor, &[402], record), 1);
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

    #[test]
    fn the_no_map_line_is_not_repeated_until_another_line_intervenes() {
        let mut app = app(false);
        app.init_resource::<EventMapPreview>();
        let refuse = |app: &mut App| {
            app.world_mut()
                .resource_mut::<EventMapPreview>()
                .refuse(291, Some(2309));
            app.update();
            emitted(app).len()
        };
        assert_eq!(refuse(&mut app), 1);
        assert_eq!(refuse(&mut app), 0, "same line twice in a row");
        app.world_mut()
            .resource_mut::<EventMapPreview>()
            .refuse_no_area_map(291);
        app.update();
        assert_eq!(emitted(&mut app).len(), 1);
        assert_eq!(
            refuse(&mut app),
            1,
            "after the area refusal it prints again"
        );
    }

    #[test]
    fn a_marker_on_no_map_prints_the_area_refusal_each_request() {
        let mut app = app(false);
        app.init_resource::<EventMapPreview>();
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<EventMapPreview>()
                .refuse_no_area_map(291);
            app.update();
            assert_eq!(
                emitted(&mut app),
                [CommandFeedback::game_message(MessageResource::Refusals, 97)]
            );
        }
    }
}
