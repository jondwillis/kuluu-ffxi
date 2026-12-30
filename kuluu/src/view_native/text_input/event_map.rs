use super::*;

use std::ops::DerefMut;
use std::time::Duration;

use ffxi_dat::main_dll::ZoneMapRecord;
use kuluu_render::hud::event_picture::EventPicture;
use kuluu_render::hud::map_screen::{
    map_open, EventMapSelection, MapMarker, MapMarkers, MapScreenState,
};
use kuluu_render::minimap::retail::{event_marker_world, MapCalibration, MinimapDatRoot};
use kuluu_render::scheduler_runtime::{CutsceneMotionDone, MAP_CLOSE_HOLD_KEY};

/// One interface update of the reference at the baseline 30 FPS. The close counts in these and
/// runs on the clock, so Kuluu keeps the 30 FPS length at each frame rate
/// (docs/charts/npc-event-load-waits.md).
const UPDATE: Duration = Duration::from_nanos(33_333_333);
/// The fade out of a fully open map window. One more update ends the window.
const FADE: Duration = UPDATE.saturating_mul(16);
/// The fade in of a map window. A close during it starts from the opacity reached.
const OPENING: Duration = UPDATE.saturating_mul(16);
/// The frame close that follows the end of the window.
const UNWIND: Duration = UPDATE.saturating_mul(13);
/// A fully open window from its close request until it is gone: fade, end and frame close.
const WINDOW_CLOSE: Duration = UPDATE.saturating_mul(30);

/// The map surface that still fades out.
#[derive(Clone, Copy)]
struct Fade {
    start: Duration,
    length: Duration,
}

impl Fade {
    /// The elapsed time at which the window ends and its frame starts to close.
    fn surface_end(self) -> Duration {
        self.start + self.length + UPDATE
    }

    fn opacity(self, now: Duration) -> f32 {
        let done = now.saturating_sub(self.start).as_secs_f32() / self.length.as_secs_f32();
        1.0 - done.min(1.0)
    }
}

/// The event map closes that are not reported yet.
#[derive(Resource, Default)]
pub struct ClosingWindows {
    /// The elapsed time of this update.
    now: Duration,
    /// The elapsed time at which the event map window opened.
    opened: Option<Duration>,
    fade: Option<Fade>,
    /// The elapsed time at which each closed window is gone.
    gone: Vec<Duration>,
    /// The zone that the closes belong to.
    zone: Option<u16>,
}

impl ClosingWindows {
    /// Starts the fade of the Map window. A close during the fade ends with the first one.
    fn close_map(&mut self) {
        let fade = match self.fade {
            Some(fade) => fade,
            None => {
                let shown = self.opened.map_or(1.0, |opened| {
                    self.now.saturating_sub(opened).as_secs_f64() / OPENING.as_secs_f64()
                });
                // The opening fade starts half way along the opacity range of the close.
                let length = if shown < 1.0 {
                    FADE.mul_f64((1.0 + shown) / 2.0)
                } else {
                    FADE
                };
                Fade {
                    start: self.now,
                    length,
                }
            }
        };
        self.fade = Some(fade);
        self.gone.push(fade.surface_end() + UNWIND);
    }

    /// A close with no map window on the screen: an event picture, or nothing to wait for.
    fn close(&mut self, window_open: bool) {
        let wait = if window_open {
            WINDOW_CLOSE
        } else {
            Duration::ZERO
        };
        self.gone.push(self.now + wait);
    }

    /// Makes each pending close due now. Returns true while the map surface still fades, so the
    /// caller removes it.
    fn end(&mut self) -> bool {
        for gone in &mut self.gone {
            *gone = self.now;
        }
        self.fade.take().is_some()
    }

    /// Takes the closes that are over and returns their count.
    fn take_finished(&mut self) -> usize {
        let before = self.gone.len();
        self.gone.retain(|gone| *gone > self.now);
        before - self.gone.len()
    }
}

fn report_closes(
    closing: &mut ClosingWindows,
    motion_done: &mut MessageWriter<CutsceneMotionDone>,
) {
    for _ in 0..closing.take_finished() {
        motion_done.write(CutsceneMotionDone {
            actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
            key: MAP_CLOSE_HOLD_KEY,
        });
    }
}

/// Ends each pending close and removes a map that still fades.
fn end_closes(closing: &mut ClosingWindows, mode: &mut InputMode, map_state: &mut MapScreenState) {
    if closing.end() {
        close_event_map(mode, map_state);
    }
}

/// Draws the fade and removes the Map window when the fade is over.
fn advance_fade(
    closing: &mut ClosingWindows,
    mode: &mut InputMode,
    map_state: &mut MapScreenState,
) {
    let Some(fade) = closing.fade else {
        return;
    };
    if closing.now >= fade.surface_end() || !map_open(mode) {
        closing.fade = None;
        close_event_map(mode, map_state);
    } else {
        map_state.close_opacity = Some(fade.opacity(closing.now));
    }
}

/// A logout ends each pending close.
pub fn end_event_map_closes(
    mut closing: ResMut<ClosingWindows>,
    mode: Option<ResMut<InputMode>>,
    map_state: Option<ResMut<MapScreenState>>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    if let (Some(mut mode), Some(mut map_state)) = (mode, map_state) {
        end_closes(&mut closing, &mut mode, &mut map_state);
    } else {
        closing.end();
    }
    report_closes(&mut closing, &mut motion_done);
}

/// Applies event map requests in the order published by the VM.
pub fn event_map_sync_system(
    time: Res<Time>,
    mut closing: ResMut<ClosingWindows>,
    state: Res<SceneState>,
    events: Res<kuluu_render::EventLog>,
    mut cursor: Local<u64>,
    mut mode: ResMut<InputMode>,
    mut map_state: ResMut<MapScreenState>,
    mut markers: ResMut<MapMarkers>,
    mut picture: ResMut<EventPicture>,
    root: Option<Res<MinimapDatRoot>>,
    mut calibration: Option<ResMut<MapCalibration>>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    closing.now = time.elapsed();
    apply_event_maps(
        &mut closing,
        state.snapshot.zone_id,
        &events,
        &mut cursor,
        &mut mode,
        &mut map_state,
        &mut markers,
        &mut picture,
        |zone, submap| {
            calibration
                .as_mut()?
                .event_record(root.as_deref()?, zone, submap)
        },
    );
    report_closes(&mut closing, &mut motion_done);
}

fn apply_event_maps(
    closing: &mut ClosingWindows,
    live_zone: Option<u16>,
    events: &kuluu_render::EventLog,
    cursor: &mut u64,
    mode: &mut InputMode,
    map_state: &mut MapScreenState,
    markers: &mut impl DerefMut<Target = MapMarkers>,
    picture: &mut EventPicture,
    mut record: impl FnMut(u16, i16) -> Option<(u8, ZoneMapRecord)>,
) {
    if closing.zone != live_zone {
        closing.zone = live_zone;
        end_closes(closing, mode, map_state);
    }
    let total = events.pushed_total;
    let len = events.recent.len() as u64;
    let first_global = total - len;
    for i in (*cursor).max(first_global)..total {
        use kuluu_snapshot::ViewerEvent;
        let event = &events.recent[(i - first_global) as usize];
        match event {
            ViewerEvent::MapOpen { map_id, .. } | ViewerEvent::MapOpenOnSubmap { map_id, .. } => {
                let requested = match event {
                    ViewerEvent::MapOpenOnSubmap { submap, .. } => *submap,
                    _ => 0,
                };
                // A new map replaces one that is closing.
                end_closes(closing, mode, map_state);
                let was_open = map_state.event_view;
                match record(*map_id, requested) {
                    Some((_, row)) if row.is_event_picture() => {
                        close_event_map(mode, map_state);
                        picture.open(row);
                    }
                    _ => {
                        picture.close();
                        open_event_map(*map_id, requested, live_zone, mode, map_state, &mut record);
                    }
                }
                if !was_open && map_state.event_view {
                    closing.opened = Some(closing.now);
                }
            }
            ViewerEvent::MapViewSet(command) => picture.command(*command),
            ViewerEvent::CutsceneEnded => {
                end_closes(closing, mode, map_state);
                picture.close();
            }
            ViewerEvent::MapMarkerPlaced {
                map_id,
                x_milli,
                y_milli,
                label,
            }
            | ViewerEvent::MapMarkerInSlot {
                map_id,
                x_milli,
                y_milli,
                label,
                ..
            } => {
                let slot = match event {
                    ViewerEvent::MapMarkerInSlot { slot, .. } => Some(*slot),
                    _ => None,
                };
                // A map that fades out takes no new page and no new focus.
                let shown = map_state.event_view && closing.fade.is_none();
                let row = if shown {
                    open_event_map(*map_id, -1, live_zone, mode, map_state, &mut record)
                } else {
                    record(*map_id, -1).map(|(_, row)| row)
                };
                let position = row.map(|row| event_marker_world(&row, *x_milli, *y_milli));
                if let Some(world) = store_event_marker(markers, *map_id, slot, position, label) {
                    if shown {
                        map_state.focus = Some(Vec2::new(world.x, world.z));
                    }
                }
            }
            kuluu_snapshot::ViewerEvent::MapClosed => {
                if map_state.event_view && map_open(mode) {
                    closing.close_map();
                } else {
                    closing.close(picture.is_open() || map_state.event_view);
                    close_event_map(mode, map_state);
                }
                picture.close();
            }
            ViewerEvent::MapMarkerRemoved { map_id, slot } => {
                let open_zone = map_state
                    .event_view
                    .then(|| map_state.event_selection.map(|s| s.record.zone_id))
                    .flatten();
                // A named zone loads its page hidden in the reference, which
                // ends an open event map
                // (docs/event-map-page-marker-static-research-implement-ad37-w19-20261216.json).
                if map_id.is_some() && map_state.event_view {
                    close_event_map(mode, map_state);
                }
                if let Some(zone) = map_id.or(open_zone) {
                    write_landmark(markers, zone, usize::from(*slot), None);
                }
            }
            _ => {}
        }
    }
    *cursor = total;
    advance_fade(closing, mode, map_state);
}

/// The event opens the Markers list and keeps the live surface for its main floor.
fn open_event_map(
    map_id: u16,
    requested_submap: i16,
    live_zone: Option<u16>,
    mode: &mut InputMode,
    map_state: &mut MapScreenState,
    record: &mut impl FnMut(u16, i16) -> Option<(u8, ZoneMapRecord)>,
) -> Option<ZoneMapRecord> {
    if let Some(active) = map_state.event_selection {
        if active.record.zone_id == map_id
            && (requested_submap < 0 || active.requested_submap == requested_submap)
        {
            return Some(active.record);
        }
    }
    let Some((index, row)) = record(map_id, requested_submap) else {
        close_event_map(mode, map_state);
        return None;
    };
    let already_open = matches!(
        mode,
        InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::Map)
    );
    if !already_open {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        *mode = InputMode::Menu(stack);
    }
    map_state.viewed = (live_zone != Some(map_id) || index != 0).then_some((map_id, index));
    map_state.event_selection = Some(EventMapSelection {
        requested_submap,
        record: row,
    });
    map_state.enter_event_view();
    Some(row)
}

fn store_event_marker(
    markers: &mut impl DerefMut<Target = MapMarkers>,
    zone: u16,
    slot: Option<u16>,
    position: Option<kuluu_snapshot::Vec3>,
    label: &str,
) -> Option<kuluu_snapshot::Vec3> {
    let event_slots = markers.landmark_slots(zone);
    let index = match slot {
        Some(index) => usize::from(index),
        // Previous snapshots omitted the slot. Keep repeated labels on the same event page.
        None => event_slots
            .iter()
            .position(|marker| marker.is_some_and(|marker| marker.label == label))
            .or_else(|| event_slots.iter().position(Option::is_none))?,
    };
    let previous = event_slots.get(index)?;
    let world = position.or_else(|| previous.and_then(|marker| marker.world));
    write_landmark(
        markers,
        zone,
        index,
        Some(MapMarker {
            world,
            label: label.to_owned(),
            slot: None,
        }),
    );
    world
}

/// Writes a landmark slot only when its content differs: a mutable borrow of
/// `MapMarkers` alone marks it changed, and a change saves the marker file.
fn write_landmark(
    markers: &mut impl DerefMut<Target = MapMarkers>,
    zone: u16,
    index: usize,
    marker: Option<MapMarker>,
) {
    let slots = markers.landmark_slots(zone);
    let Some(held) = slots.get(index) else {
        return;
    };
    let content = |m: &MapMarker| (m.world, m.label.clone());
    if held.map(content) != marker.as_ref().map(content) {
        markers.set_landmark(zone, index, marker);
    }
}

/// Close the event-opened Map. An event-driven close lands back in the world
/// even when a player-opened /map would pop to the Root command menu.
fn close_event_map(
    mode: &mut InputMode,
    map_state: &mut kuluu_render::hud::map_screen::MapScreenState,
) {
    let is_top = matches!(
        mode,
        InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::Map)
    );
    if !is_top {
        return;
    }
    *mode = InputMode::World;
    map_state.reset();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::world::World;
    use kuluu_render::hud::map_screen::{MapMarkers, MapScreenState, MapSubMode};
    use kuluu_snapshot::ViewerEvent;

    fn world_with_zone(zone: Option<u16>) -> World {
        let mut world = World::new();
        let mut scene_state = SceneState::default();
        scene_state.snapshot.zone_id = zone;
        world.insert_resource(scene_state);
        world.insert_resource(kuluu_render::EventLog::default());
        world.insert_resource(InputMode::World);
        world.insert_resource(MapScreenState::default());
        world.insert_resource(MapMarkers::default());
        world.insert_resource(EventPicture::default());
        world.insert_resource(ClosingWindows::default());
        world.insert_resource(Cursor::default());
        world.clear_trackers();
        world
    }

    /// The event log position that the runs of one test share.
    #[derive(Resource, Default)]
    struct Cursor(u64);

    fn run(world: &mut World) -> usize {
        run_after(world, Duration::ZERO)
    }

    /// One update `step` after the last one. Returns the closes it reports.
    fn run_after(world: &mut World, step: Duration) -> usize {
        let mut state = bevy::ecs::system::SystemState::<(
            Res<SceneState>,
            Res<kuluu_render::EventLog>,
            ResMut<Cursor>,
            ResMut<InputMode>,
            ResMut<MapScreenState>,
            ResMut<MapMarkers>,
            ResMut<EventPicture>,
            ResMut<ClosingWindows>,
        )>::new(world);
        let (
            scene,
            events,
            mut cursor,
            mut mode,
            mut map_state,
            mut markers,
            mut picture,
            mut closing,
        ) = state.get_mut(world).expect("event-map params");
        closing.now += step;
        apply_event_maps(
            &mut closing,
            scene.snapshot.zone_id,
            &events,
            &mut cursor.0,
            &mut mode,
            &mut map_state,
            &mut markers,
            &mut picture,
            |zone, _| {
                Some((
                    0,
                    ZoneMapRecord {
                        area_index: 0,
                        zone_id: zone,
                        sub_zone_id: 0,
                        file_id: if zone as i16 >= 0 { 5481 } else { 0xD417 + 141 },
                        key_item: Some(386),
                        size: 640,
                        x_offset: -272,
                        y_offset: -208,
                    },
                ))
            },
        );
        closing.take_finished()
    }

    fn open_map(world: &mut World) {
        push(
            world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 234,
                submap: 0,
                tutorial: true,
            },
        );
        run(world);
    }

    /// A map that has finished its opening fade, then a close request.
    fn close_open_map(world: &mut World) {
        open_map(world);
        assert_eq!(run_after(world, OPENING), 0);
        push(world, ViewerEvent::MapClosed);
        assert_eq!(run(world), 0);
    }

    fn close_opacity(world: &World) -> Option<f32> {
        world.resource::<MapScreenState>().close_opacity
    }

    #[test]
    fn a_map_close_fades_and_is_reported_30_frames_later() {
        let mut world = world_with_zone(Some(234));
        close_open_map(&mut world);
        assert_eq!(close_opacity(&world), Some(1.0));
        for frame in 1..30 {
            assert_eq!(run_after(&mut world, UPDATE), 0, "frame {frame}");
            assert_eq!(mode_is_map_open(&world), frame < 17, "frame {frame}");
            if frame == 8 {
                let opacity = close_opacity(&world).expect("fading");
                assert!((opacity - 0.5).abs() < 0.01, "{opacity}");
            }
        }
        assert_eq!(run_after(&mut world, UPDATE), 1);
        assert_eq!(run_after(&mut world, WINDOW_CLOSE), 0);
        assert_eq!(close_opacity(&world), None);
    }

    #[test]
    fn a_close_during_the_opening_fade_is_shorter() {
        let mut world = world_with_zone(Some(234));
        open_map(&mut world);
        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        let reported = (1..=30)
            .find(|_| run_after(&mut world, UPDATE) == 1)
            .expect("reported");
        assert_eq!(reported, 22);
    }

    #[test]
    fn an_event_end_or_a_zone_change_during_the_close_reports_it_once() {
        let mut world = world_with_zone(Some(234));
        close_open_map(&mut world);
        push(&mut world, ViewerEvent::CutsceneEnded);
        assert_eq!(run_after(&mut world, UPDATE), 1);
        assert!(mode_is_world(&world));
        assert_eq!(run_after(&mut world, WINDOW_CLOSE), 0);

        let mut world = world_with_zone(Some(234));
        close_open_map(&mut world);
        world.resource_mut::<SceneState>().snapshot.zone_id = None;
        assert_eq!(run_after(&mut world, UPDATE), 1);
        assert!(mode_is_world(&world));
        assert_eq!(run_after(&mut world, WINDOW_CLOSE), 0);
    }

    #[test]
    fn a_new_map_during_the_close_replaces_it_and_reports_it_once() {
        let mut world = world_with_zone(Some(234));
        close_open_map(&mut world);
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 238,
                submap: 0,
                tutorial: false,
            },
        );
        assert_eq!(run_after(&mut world, UPDATE), 1);
        assert_eq!(run_after(&mut world, WINDOW_CLOSE), 0);
        assert!(mode_is_map_open(&world));
        assert_eq!(close_opacity(&world), None);
    }

    #[test]
    fn a_logout_during_the_close_reports_it_once() {
        use bevy::prelude::{App, Update};

        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .init_resource::<MapScreenState>()
            .init_resource::<ClosingWindows>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(Update, end_event_map_closes);
        app.world_mut().resource_mut::<ClosingWindows>().close(true);
        app.update();
        app.update();
        let done = app
            .world()
            .resource::<bevy::prelude::Messages<CutsceneMotionDone>>();
        assert_eq!(done.len(), 1);
    }

    fn mode_is_map_open(world: &World) -> bool {
        matches!(
            world.resource::<InputMode>(),
            InputMode::Menu(stack)
                if stack.current().is_some_and(|l| l.kind == MenuKind::Map)
        )
    }

    fn mode_is_world(world: &World) -> bool {
        matches!(world.resource::<InputMode>(), InputMode::World)
    }

    fn push(world: &mut World, ev: ViewerEvent) {
        world.resource_mut::<kuluu_render::EventLog>().push(ev);
    }

    #[test]
    fn a_frame_with_no_marker_change_leaves_map_markers_unchanged() {
        use bevy::prelude::{App, DetectChanges, Update};

        #[derive(Resource, Default)]
        struct Changed(bool);

        let mut app = App::new();
        app.insert_resource(SceneState::default())
            .init_resource::<Time>()
            .init_resource::<kuluu_render::EventLog>()
            .insert_resource(InputMode::World)
            .init_resource::<MapScreenState>()
            .init_resource::<MapMarkers>()
            .init_resource::<EventPicture>()
            .init_resource::<ClosingWindows>()
            .init_resource::<Changed>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    event_map_sync_system,
                    |markers: Res<MapMarkers>, mut changed: ResMut<Changed>| {
                        changed.0 = markers.is_changed();
                    },
                )
                    .chain(),
            );
        app.update();
        app.update();
        assert!(!app.world().resource::<Changed>().0);

        for expected in [true, false] {
            push(app.world_mut(), marker(238, 2, "Old"));
            app.update();
            assert_eq!(app.world().resource::<Changed>().0, expected);
        }
        for expected in [true, false] {
            let removed = ViewerEvent::MapMarkerRemoved {
                map_id: Some(238),
                slot: 2,
            };
            push(app.world_mut(), removed);
            app.update();
            assert_eq!(app.world().resource::<Changed>().0, expected);
        }
    }

    #[test]
    fn a_close_is_reported_when_the_window_would_be_gone() {
        let mut closing = ClosingWindows::default();
        let start = Duration::from_secs(5);
        closing.now = start;
        closing.close(true);
        assert_eq!(closing.take_finished(), 0);
        closing.now = start + Duration::from_millis(990);
        assert_eq!(closing.take_finished(), 0);
        closing.now = start + WINDOW_CLOSE;
        assert_eq!(closing.take_finished(), 1);
        assert_eq!(closing.take_finished(), 0);

        closing.close(false);
        assert_eq!(closing.take_finished(), 1, "no window, no wait");
    }

    #[test]
    fn map_open_opens_the_surface_on_the_live_zone() {
        let mut world = world_with_zone(Some(230));
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 230,
                submap: 0,
                tutorial: true,
            },
        );
        run(&mut world);

        assert!(mode_is_map_open(&world));
        let map_state = world.resource::<MapScreenState>();
        assert_eq!(map_state.viewed, None, "live zone shows the live map");
    }

    #[test]
    fn an_event_map_opens_on_the_marker_list_and_focuses_its_marker() {
        let mut world = world_with_zone(Some(234));
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 234,
                submap: 0,
                tutorial: true,
            },
        );
        push(
            &mut world,
            ViewerEvent::MapMarkerInSlot {
                map_id: 234,
                slot: 0,
                x_milli: -40_211,
                y_milli: -8_110,
                label: "Arva".into(),
            },
        );
        run(&mut world);

        let map_state = world.resource::<MapScreenState>();
        assert_eq!(map_state.mode, MapSubMode::Markers);
        assert!(map_state.event_view);
        assert_eq!(map_state.focus, Some(Vec2::new(-39.375, 6.875)));
    }

    #[test]
    fn authored_slots_keep_identical_labels_separate_and_replace_by_index() {
        let mut markers = Box::new(MapMarkers::default());
        let position = Some(kuluu_snapshot::Vec3::default());
        assert_eq!(
            store_event_marker(&mut markers, 234, Some(0), position, "Arva"),
            position
        );
        store_event_marker(&mut markers, 234, Some(1), position, "Arva");
        assert_eq!(
            store_event_marker(&mut markers, 234, Some(0), None, "Changed"),
            position
        );
        assert_eq!(
            store_event_marker(&mut markers, 234, Some(2), None, "Empty"),
            None
        );
        assert!(markers.slots(234).iter().all(Option::is_none));
        assert!(markers.for_zone(234).is_empty());
        let slots = markers.landmark_slots(234);
        assert_eq!(slots[0].unwrap().label, "Changed");
        assert_eq!(slots[1].unwrap().label, "Arva");
        assert_eq!(slots[2].unwrap().world, None);
        assert_eq!(
            store_event_marker(&mut markers, 234, Some(u16::MAX), position, "Outside"),
            None
        );
    }

    #[test]
    fn same_map_reuses_the_requested_floor_and_missing_map_closes_it() {
        let mut mode = InputMode::World;
        let mut map = MapScreenState::default();
        let floor_zero = ZoneMapRecord {
            area_index: 0,
            zone_id: 234,
            sub_zone_id: 0,
            file_id: 5481,
            key_item: None,
            size: 640,
            x_offset: -272,
            y_offset: -208,
        };
        open_event_map(234, 7, Some(234), &mut mode, &mut map, &mut |_, _| {
            Some((0, floor_zero))
        });
        assert_eq!(map.zoom.get(), 1.0);
        map.zoom.hold(1.0, 0.5);
        let zoom = map.zoom;
        for request in [-1, 7] {
            let row = open_event_map(234, request, Some(234), &mut mode, &mut map, &mut |_, _| {
                panic!("same request must retain its row")
            });
            assert_eq!(row, Some(floor_zero));
            assert_eq!(map.zoom, zoom);
        }
        let absent = open_event_map(239, -1, Some(234), &mut mode, &mut map, &mut |_, _| None);
        assert_eq!(absent, None);
        assert!(!map.event_view);
        assert!(matches!(mode, InputMode::World));
    }

    #[test]
    fn the_event_close_restores_the_player_map_zoom() {
        let mut world = world_with_zone(Some(234));
        let player = world.resource::<MapScreenState>().zoom;
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 234,
                submap: 0,
                tutorial: true,
            },
        );
        run(&mut world);
        let zoom = world.resource::<MapScreenState>().zoom.get();
        assert_eq!(zoom, kuluu_render::hud::map_screen::MapZoom::EVENT);

        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        run_after(&mut world, WINDOW_CLOSE);
        let map_state = world.resource::<MapScreenState>();
        assert!(!map_state.event_view);
        assert_eq!(map_state.zoom, player);
        assert_eq!(map_state.mode, MapSubMode::Command);
    }

    fn landmark_label(world: &World, zone: u16, slot: usize) -> Option<String> {
        world.resource::<MapMarkers>().landmark_slots(zone)[slot].map(|m| m.label.clone())
    }

    fn marker(map_id: u16, slot: u16, label: &str) -> ViewerEvent {
        ViewerEvent::MapMarkerInSlot {
            map_id,
            slot,
            x_milli: -46_430,
            y_milli: 212_363,
            label: label.into(),
        }
    }

    /// Zelala's tour (zone 238 event 960): 0xB9 clears old slots with the map
    /// closed, then 0x8D opens a page and 0xB8 fills it.
    #[test]
    fn marker_removal_clears_the_slot_and_a_named_zone_ends_the_event_map() {
        let mut world = world_with_zone(Some(238));
        push(&mut world, marker(238, 2, "Old"));
        run(&mut world);
        assert_eq!(landmark_label(&world, 238, 2).as_deref(), Some("Old"));

        push(
            &mut world,
            ViewerEvent::MapMarkerRemoved {
                map_id: Some(238),
                slot: 2,
            },
        );
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 238,
                submap: 1,
                tutorial: false,
            },
        );
        push(&mut world, marker(238, 1, "Melody Minstrel"));
        run(&mut world);
        assert_eq!(landmark_label(&world, 238, 2), None);
        assert_eq!(
            landmark_label(&world, 238, 1).as_deref(),
            Some("Melody Minstrel")
        );
        assert!(mode_is_map_open(&world));

        push(
            &mut world,
            ViewerEvent::MapMarkerRemoved {
                map_id: None,
                slot: 1,
            },
        );
        run(&mut world);
        assert_eq!(landmark_label(&world, 238, 1), None);
        assert!(mode_is_map_open(&world), "the open-map case keeps the map");

        push(
            &mut world,
            ViewerEvent::MapMarkerRemoved {
                map_id: Some(239),
                slot: 1,
            },
        );
        run(&mut world);
        assert!(mode_is_world(&world));
        assert!(!world.resource::<MapScreenState>().event_view);
    }

    #[test]
    fn a_marker_placed_with_the_map_closed_leaves_the_focus_to_the_player() {
        let mut world = world_with_zone(Some(234));
        push(
            &mut world,
            ViewerEvent::MapMarkerPlaced {
                map_id: 234,
                x_milli: -40_211,
                y_milli: -8_110,
                label: "Arva".into(),
            },
        );
        run(&mut world);

        assert_eq!(world.resource::<MapScreenState>().focus, None);
    }

    #[test]
    fn map_open_for_a_foreign_zone_sets_the_viewed_override() {
        let mut world = world_with_zone(Some(230));
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 150,
                submap: 0,
                tutorial: false,
            },
        );
        run(&mut world);

        assert_eq!(world.resource::<MapScreenState>().viewed, Some((150, 0)));
    }

    #[test]
    fn marker_upsert_places_then_replaces_the_same_label() {
        let mut world = world_with_zone(Some(230));
        push(
            &mut world,
            ViewerEvent::MapMarkerPlaced {
                map_id: 230,
                x_milli: -10264,
                y_milli: -363,
                label: "Ailevia".into(),
            },
        );
        run(&mut world);

        let markers = world.resource::<MapMarkers>();
        assert_eq!(markers.landmarks[&230].len(), 1);
        assert_eq!(markers.landmarks[&230][0].label, "Ailevia");
        assert_eq!(markers.landmarks[&230][0].world.unwrap().x, -9.375);
        assert_eq!(markers.landmarks[&230][0].world.unwrap().z, 0.625);
        assert!(markers.for_zone(230).is_empty());
        assert!(markers.slots(230).iter().all(Option::is_none));

        push(
            &mut world,
            ViewerEvent::MapMarkerPlaced {
                map_id: 230,
                x_milli: -10000,
                y_milli: 0,
                label: "Ailevia".into(),
            },
        );
        run(&mut world);

        let markers = world.resource::<MapMarkers>();
        assert_eq!(markers.landmarks[&230].len(), 1);
        assert_eq!(markers.landmarks[&230][0].world.unwrap().x, -9.375);
    }

    #[test]
    fn map_closed_returns_to_the_world_and_resets_the_surface() {
        let mut world = world_with_zone(Some(230));
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 150,
                submap: 0,
                tutorial: false,
            },
        );
        run(&mut world);
        world.resource_mut::<MapScreenState>().mode = MapSubMode::Markers;

        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        run_after(&mut world, WINDOW_CLOSE);

        assert!(mode_is_world(&world));
        let map_state = world.resource::<MapScreenState>();
        assert_eq!(map_state.mode, MapSubMode::Command);
        assert_eq!(map_state.viewed, None);
    }

    #[test]
    fn a_stale_map_close_is_ignored_while_the_surface_is_closed() {
        let mut world = world_with_zone(Some(230));
        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        assert!(mode_is_world(&world));
    }

    /// A back-to-back open + marker + close burst (an auto-advancing client produces
    /// exactly this): the sync still ends in World mode, and the placed marker survives
    /// for the player's later /map (the marker operands are in
    /// docs/bastok-opening-map-observations.md). A VM that parks at MESWAIT (0x23)
    /// between MAP_MARKER and CLOSE_MAP does not pace this way; ffxi-event's
    /// close_map_holds_until_the_player_answers_the_line pins that.
    /// Unverified: that the reference keeps an event-placed marker after the event,
    /// and holds the map open over such a line. Check: after the Bastok Mines opening
    /// event on the reference, watch the close, then open /map and look for the marker.
    #[test]
    fn event503_same_tick_open_marker_close_leaves_the_marker_not_the_map() {
        let mut world = world_with_zone(Some(230));
        push(
            &mut world,
            ViewerEvent::MapOpenOnSubmap {
                map_id: 230,
                submap: 0,
                tutorial: true,
            },
        );
        push(
            &mut world,
            ViewerEvent::MapMarkerPlaced {
                map_id: 230,
                x_milli: -10264,
                y_milli: -363,
                label: "Ailevia".into(),
            },
        );
        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        run_after(&mut world, WINDOW_CLOSE);

        assert!(mode_is_world(&world), "the burst ends back in World mode");
        let markers = world.resource::<MapMarkers>();
        assert_eq!(
            markers.landmarks[&230].len(),
            1,
            "the marker persists for the player's later /map"
        );
        assert_eq!(markers.landmarks[&230][0].label, "Ailevia");
        assert_eq!(markers.landmarks[&230][0].world.unwrap().x, -9.375);
        assert_eq!(markers.landmarks[&230][0].world.unwrap().z, 0.625);
    }
    /// A negative id from the third file table is a picture: no Map window.
    #[test]
    fn an_event_picture_opens_without_the_map_window() {
        let mut world = world_with_zone(Some(102));
        push(
            &mut world,
            ViewerEvent::MapOpen {
                map_id: (-241i16) as u16,
                tutorial: false,
            },
        );
        run(&mut world);
        assert!(world.resource::<EventPicture>().is_open());
        assert!(mode_is_world(&world));
        push(&mut world, ViewerEvent::MapClosed);
        run(&mut world);
        assert!(!world.resource::<EventPicture>().is_open());
    }
}
