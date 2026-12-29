//! Music at a zone-out that follows the end of a cutscene.

use super::*;

#[test]
fn zone_out_after_a_cutscene_end_clears_the_old_track() {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<BgmSlots>()
        .add_systems(Update, drain_music_events_system);
    {
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::MusicChanged {
            slot: 0,
            track_id: 112,
        });
        events.push(ViewerEvent::CutsceneStarted { event_id: 1376456 });
    }
    app.update();
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CutsceneEnded);
    app.update();
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::ZoneChanged {
            from: None,
            to: kuluu_snapshot::ZONE_UNKNOWN,
        });
    app.update();
    assert_eq!(
        app.world().resource::<BgmSlots>().tracks[0],
        None,
        "the ferry boarding event ends before the zone-out, so the field track fades out first"
    );

    {
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::ZoneChanged {
            from: None,
            to: 221,
        });
        events.push(ViewerEvent::MusicChanged {
            slot: 0,
            track_id: 106,
        });
    }
    app.update();
    assert_eq!(app.world().resource::<BgmSlots>().tracks[0], Some(106));
}

#[test]
fn zone_out_after_a_cutscene_that_set_the_music_keeps_the_track() {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<BgmSlots>()
        .add_systems(Update, drain_music_events_system);
    {
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::CutsceneStarted { event_id: 1376500 });
        events.push(ViewerEvent::MusicChanged {
            slot: 0,
            track_id: 128,
        });
    }
    app.update();
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CutsceneEnded);
    app.update();
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::ZoneChanged {
            from: None,
            to: kuluu_snapshot::ZONE_UNKNOWN,
        });
    app.update();
    assert_eq!(
        app.world().resource::<BgmSlots>().tracks[0],
        Some(128),
        "the airship boarding event sets 128 and the cabin zone change keeps it"
    );
}

#[test]
fn zone_out_that_closes_the_cutscene_keeps_the_old_track() {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<BgmSlots>()
        .add_systems(Update, drain_music_events_system);
    {
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::CutsceneStarted { event_id: 1376500 });
        events.push(ViewerEvent::MusicChanged {
            slot: 0,
            track_id: 109,
        });
    }
    app.update();
    {
        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::CutsceneEnded);
        events.push(ViewerEvent::ZoneChanged {
            from: None,
            to: kuluu_snapshot::ZONE_UNKNOWN,
        });
    }
    app.update();
    assert_eq!(
        app.world().resource::<BgmSlots>().tracks[0],
        Some(109),
        "a cutscene the zone-out closes is not an event-end departure"
    );
}
