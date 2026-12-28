//! Music from the slot event to the playing entity.

use super::*;

const ZONE_DAY_TRACK: u16 = 101;

fn bgm_app(install: PathBuf) -> App {
    let mut app = App::new();
    app.add_plugins(bevy::MinimalPlugins);
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<PcmAudio>();
    app.insert_resource(BgmSlots {
        install_root: Some(install),
        ..Default::default()
    })
    .init_resource::<EventLog>()
    .init_resource::<BgmPlaybackState>()
    .init_resource::<AudioMuteState>()
    .init_resource::<kuluu_render_core::snapshot::SceneState>()
    .add_message::<kuluu_render_core::snapshot::ToastEvent>()
    .add_systems(
        Update,
        (
            drain_music_events_system,
            apply_bgm_system,
            drive_slot_gain_system,
        )
            .chain(),
    );
    app
}

fn change_music(app: &mut App, track_id: u16) {
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::MusicChanged { slot: 0, track_id });
}

fn set_music_volume(app: &mut App, slot: u8, volume: u8) {
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::MusicVolumeChanged {
            slot,
            volume,
            fade_frames: 0,
        });
}

/// The volume the stream on `entity` started at.
fn start_volume(app: &App, entity: Entity) -> f32 {
    app.world()
        .get::<PlaybackSettings>(entity)
        .expect("playback settings")
        .volume
        .to_linear()
}

/// Updates until the music's entity is up; the decode runs on a task.
fn await_bgm_entity(app: &mut App) -> Entity {
    const DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);
    let started = std::time::Instant::now();
    loop {
        app.update();
        if let Some(entity) = app.world().resource::<BgmSlots>().active_entity {
            return entity;
        }
        assert!(started.elapsed() < DEADLINE, "the track never started");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// An uncompressed mono track (ffxi-audio/src/header.rs `parse_bgw`) with no loop point.
fn write_pcm_track(install: &std::path::Path, track_id: u16, samples: &[i16]) {
    write_pcm_track_looping(install, track_id, samples, -1);
}

/// [`write_pcm_track`] with a loop point in frames; -1 is none.
fn write_pcm_track_looping(
    install: &std::path::Path,
    track_id: u16,
    samples: &[i16],
    loop_frame: i32,
) {
    let mut bytes = vec![0u8; 48];
    bytes[..8].copy_from_slice(b"BGMStrea");
    bytes[0x0C..0x10].copy_from_slice(&1u32.to_le_bytes());
    bytes[0x18..0x1C].copy_from_slice(&(samples.len() as u32).to_le_bytes());
    bytes[0x1C..0x20].copy_from_slice(&loop_frame.to_le_bytes());
    bytes[0x20..0x24].copy_from_slice(&44100u32.to_le_bytes());
    bytes[0x2E] = 1;
    bytes[0x2F] = 1;
    bytes.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    let data = install.join("sound/win/music/data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join(format!("music{track_id:03}.bgw")), bytes).unwrap();
}

#[test]
fn a_track_decodes_on_a_task_and_then_starts() {
    const SILENT_TRACK: u16 = 999;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-decode-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX, 0, i16::MIN]);
    let mut app = bgm_app(install.clone());

    change_music(&mut app, SILENT_TRACK);
    app.update();
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.active, Some((0, SILENT_TRACK)));
    assert!(slots.active_entity.is_none());

    change_music(&mut app, ZONE_DAY_TRACK);
    let entity = await_bgm_entity(&mut app);
    let handle = app
        .world()
        .get::<AudioPlayer<PcmAudio>>(entity)
        .expect("player")
        .0
        .clone();
    let pcm = app
        .world()
        .resource::<Assets<PcmAudio>>()
        .get(&handle)
        .expect("decoded track");
    assert_eq!(pcm.samples.len(), 4);
    assert_eq!(pcm.loop_start_sample, None);
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn a_track_with_no_loop_point_ends_and_stays_silent_until_the_next_selection() {
    const NEXT_TRACK: u16 = 102;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-once-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX, 0, i16::MIN]);
    write_pcm_track(&install, NEXT_TRACK, &[0, i16::MIN]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let entity = await_bgm_entity(&mut app);

    let mut source = playing_pcm(&app, entity).decoder();
    assert_eq!(source.by_ref().take(16).count(), 4);
    assert_eq!(source.next(), None);
    for _ in 0..3 {
        app.update();
    }
    let slots = app.world().resource::<BgmSlots>();
    assert!(slots.stream_ran_out());
    assert_eq!(slots.active, Some((0, ZONE_DAY_TRACK)));
    assert_eq!(slots.active_entity, Some(entity), "nothing starts it again");

    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::EventMusicRestart);
    app.update();
    let restarted = await_bgm_entity(&mut app);
    assert_ne!(restarted, entity, "an event restarts the stopped stream");
    assert!(!app.world().resource::<BgmSlots>().stream_ran_out());

    change_music(&mut app, NEXT_TRACK);
    app.update();
    let next = await_bgm_entity(&mut app);
    assert_eq!(playing_pcm(&app, next).samples.len(), 2);
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn a_track_with_a_loop_point_still_loops() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-loop-{}", std::process::id()));
    write_pcm_track_looping(&install, ZONE_DAY_TRACK, &[0, i16::MAX, 0, i16::MIN], 2);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let entity = await_bgm_entity(&mut app);

    let pcm = playing_pcm(&app, entity);
    // The header counts the loop point from one.
    assert_eq!(pcm.loop_start_sample, Some(1));
    assert_eq!(pcm.decoder().take(16).count(), 16);
    assert!(!app.world().resource::<BgmSlots>().stream_ran_out());
    std::fs::remove_dir_all(install).unwrap();
}

/// The next track decodes while the old one fades; a stop in that time drops it.
#[test]
fn a_stop_during_a_decode_starts_nothing() {
    const NEXT_TRACK: u16 = 102;
    const SILENCE: u16 = 0;
    let past_the_start =
        std::time::Duration::from_secs_f32(BGM_SWITCH_FADE_OUT_SECS + BGM_SWITCH_GAP_SECS + 0.5);
    let install = std::env::temp_dir().join(format!("kuluu-bgm-stop-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    write_pcm_track(&install, NEXT_TRACK, &[0, i16::MIN]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    await_bgm_entity(&mut app);

    change_music(&mut app, NEXT_TRACK);
    app.update();
    assert!(app.world().resource::<BgmSlots>().active_entity.is_none());
    change_music(&mut app, SILENCE);
    let stopped = std::time::Instant::now();
    while stopped.elapsed() < past_the_start {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.active, None);
    assert!(slots.active_entity.is_none());
    std::fs::remove_dir_all(install).unwrap();
}

/// The started line reports the file's loop point in frames, not in interleaved samples.
#[test]
fn a_decoded_track_keeps_its_loop_frame() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let install = root.root();
    let path = find_audio(install, AudioKind::Bgm, u32::from(ZONE_DAY_TRACK)).expect("track");
    let file = decode_file(&path).expect("decode");
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let task = bgm_switch::decode_bgm_task(install.to_path_buf(), ZONE_DAY_TRACK);
    let decoded = future::block_on(task).expect("decoded");
    assert_eq!(decoded.loop_frame, file.loop_start_sample);
    assert_eq!(decoded.frames, file.frames());
}

#[test]
fn a_track_due_while_muted_starts_after_the_unmute() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-mute-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    let mut app = bgm_app(install.clone());
    app.world_mut().resource_mut::<AudioMuteState>().bgm = true;
    change_music(&mut app, ZONE_DAY_TRACK);
    for _ in 0..3 {
        app.update();
        assert!(app.world().resource::<BgmSlots>().active_entity.is_none());
    }
    app.world_mut().resource_mut::<AudioMuteState>().bgm = false;
    await_bgm_entity(&mut app);
    std::fs::remove_dir_all(install).unwrap();
}

/// The lobby lifts its volume in the same frame it drops its track, and the
/// outgoing track must not take the in-world level.
#[test]
fn the_title_track_fades_out_from_the_title_volume() {
    const TITLE_TRACK: u16 = 34;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-title-{}", std::process::id()));
    write_pcm_track(&install, TITLE_TRACK, &[0, i16::MAX]);
    let mut app = bgm_app(install.clone());
    let half = title_audio(50);
    app.insert_resource(TitleMusic(Some(TitleTrack::chosen(TITLE_TRACK))));
    app.world_mut().resource_mut::<AudioMuteState>().title = Some(half);
    let title_track = await_bgm_entity(&mut app);

    app.world_mut().resource_mut::<TitleMusic>().0 = None;
    app.world_mut().resource_mut::<AudioMuteState>().title = None;
    app.update();

    let mute = *app.world().resource::<AudioMuteState>();
    let fade = app.world().get::<AudioFade>(title_track).expect("fade-out");
    assert_eq!(fade.volume(0.0, &mute), half.music_gain);
    std::fs::remove_dir_all(install).unwrap();
}

/// A track that names its own fade starts after that fade and the usual gap.
#[test]
fn the_next_title_track_waits_for_the_fade_it_names() {
    const LEAD_FADE_SECS: f32 = 6.0;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-lead-{}", std::process::id()));
    write_pcm_track(&install, 34, &[0, i16::MAX]);
    let mut app = bgm_app(install.clone());
    app.insert_resource(TitleMusic(Some(TitleTrack::chosen(34))));
    let first = await_bgm_entity(&mut app);

    app.insert_resource(TitleMusic(Some(TitleTrack {
        id: 108,
        lead_fade_secs: LEAD_FADE_SECS,
    })));
    app.update();

    let fade = app.world().get::<AudioFade>(first).expect("fade-out");
    assert_eq!(fade.duration, LEAD_FADE_SECS);
    assert!(fade.db_linear);
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.active, Some((TITLE_SLOT, 108)));
    assert!(slots.active_entity.is_none());
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn an_event_volume_ducks_the_playing_stream_and_not_the_next_track() {
    const EVENT_TRACK: u16 = 102;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-duck-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    write_pcm_track(&install, EVENT_TRACK, &[0, i16::MIN]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let zone_stream = await_bgm_entity(&mut app);

    set_music_volume(&mut app, kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT, 0);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::CutsceneEnded);
    app.update();
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.live_gain, 0.0, "the level outlasts the event");
    assert_eq!(slots.slot_gain, [UNITY_SLOT_GAIN; SLOT_COUNT]);
    assert_eq!(slots.active_entity, Some(zone_stream));

    change_music(&mut app, EVENT_TRACK);
    app.update();
    let fade = app.world().get::<AudioFade>(zone_stream).expect("fade-out");
    assert_eq!(fade.from, 0.0, "the old stream fades from its own level");
    let next = await_bgm_entity(&mut app);
    assert_eq!(
        app.world().resource::<BgmSlots>().live_gain,
        UNITY_SLOT_GAIN
    );
    let mute = *app.world().resource::<AudioMuteState>();
    assert_eq!(start_volume(&app, next), mute.bgm_gain());
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn a_slot_volume_waits_for_the_slots_next_stream() {
    const EVENT_TRACK: u16 = 102;
    const VOLUME: u8 = 64;
    let level = f32::from(VOLUME) / 127.0;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-slot-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    write_pcm_track(&install, EVENT_TRACK, &[0, i16::MIN]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let zone_stream = await_bgm_entity(&mut app);

    change_music(&mut app, ZONE_DAY_TRACK);
    set_music_volume(&mut app, 0, VOLUME);
    app.update();
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.active_entity, Some(zone_stream));
    assert_eq!(slots.live_gain, UNITY_SLOT_GAIN);

    change_music(&mut app, EVENT_TRACK);
    set_music_volume(&mut app, 0, VOLUME);
    app.update();
    let next = await_bgm_entity(&mut app);
    assert_eq!(app.world().resource::<BgmSlots>().live_gain, level);
    let mute = *app.world().resource::<AudioMuteState>();
    assert_eq!(start_volume(&app, next), mute.bgm_gain() * level);
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn an_event_restart_ignores_the_slot_volume_and_the_ramp() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-restart-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let stopped = await_bgm_entity(&mut app);

    set_music_volume(&mut app, 0, 32);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::MusicVolumeChanged {
            slot: kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT,
            volume: 0,
            fade_frames: 600,
        });
    app.update();
    app.world_mut().despawn(stopped);
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::EventMusicRestart);

    let restarted = await_bgm_entity(&mut app);
    assert_ne!(restarted, stopped);
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.live_gain, UNITY_SLOT_GAIN);
    assert_eq!(slots.live_ramp, None);
    let mute = *app.world().resource::<AudioMuteState>();
    assert_eq!(start_volume(&app, restarted), mute.bgm_gain());
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn a_volume_for_a_requested_song_does_not_reach_its_stream() {
    const EVENT_TRACK: u16 = 102;
    const VOLUME: u8 = 64;
    let install = std::env::temp_dir().join(format!("kuluu-bgm-request-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    write_pcm_track(&install, EVENT_TRACK, &[0, i16::MIN]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    await_bgm_entity(&mut app);

    change_music(&mut app, EVENT_TRACK);
    set_music_volume(&mut app, 0, VOLUME);
    app.update();
    change_music(&mut app, EVENT_TRACK);
    set_music_volume(&mut app, 0, 32);
    app.update();
    await_bgm_entity(&mut app);
    assert_eq!(
        app.world().resource::<BgmSlots>().live_gain,
        f32::from(VOLUME) / 127.0
    );
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn a_music_volume_setting_change_ends_an_event_level() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-setting-{}", std::process::id()));
    write_pcm_track(&install, ZONE_DAY_TRACK, &[0, i16::MAX]);
    let mut app = bgm_app(install.clone());
    change_music(&mut app, ZONE_DAY_TRACK);
    let stream = await_bgm_entity(&mut app);
    set_music_volume(&mut app, kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT, 0);
    app.update();
    assert_eq!(app.world().resource::<BgmSlots>().live_gain, 0.0);

    app.world_mut().resource_mut::<AudioMuteState>().sfx = true;
    app.update();
    assert_eq!(app.world().resource::<BgmSlots>().live_gain, 0.0);

    app.world_mut().resource_mut::<AudioMuteState>().music = 0.5;
    app.update();
    let slots = app.world().resource::<BgmSlots>();
    assert_eq!(slots.live_gain, UNITY_SLOT_GAIN);
    assert_eq!(slots.active_entity, Some(stream));
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn bgm_pipeline_end_to_end_with_real_install() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut app = bgm_app(root.root().to_path_buf());
    change_music(&mut app, ZONE_DAY_TRACK);
    let entity = await_bgm_entity(&mut app);
    assert_eq!(
        app.world().resource::<BgmSlots>().active,
        Some((0, ZONE_DAY_TRACK))
    );
    assert!(
        app.world().get::<AudioPlayer<PcmAudio>>(entity).is_some(),
        "the spawned entity should carry an AudioPlayer<PcmAudio> component"
    );
}

/// The zone-in flag, not the Mog House area, picks the Mog House song.
#[test]
fn the_mog_house_song_follows_the_zone_in_flag() {
    let room = kuluu_snapshot::MyRoom {
        model: 724,
        sub_map: 0,
    };
    for (myroom, flag, expected) in [
        (None, true, (MOG_HOUSE_SLOT, MOG_HOUSE_BGM)),
        (Some(room), false, (ZONE_DAY_SLOT, ZONE_DAY_TRACK)),
    ] {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<Time>()
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .add_systems(
                Update,
                (drain_music_events_system, derive_bgm_playback_state).chain(),
            );
        {
            let mut scene = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            scene.snapshot.myroom = myroom;
            scene.snapshot.mog_house_music = flag;
        }
        change_music(&mut app, ZONE_DAY_TRACK);
        app.update();
        let world = app.world();
        assert_eq!(
            resolve_audible_slot(
                world.resource::<BgmSlots>(),
                world.resource::<BgmPlaybackState>()
            ),
            Some(expected),
            "flag {flag}"
        );
    }
}

const BATTLE_TRACK: u16 = 102;
const PARTY_BATTLE_TRACK: u16 = 103;
const PLAYED_SAMPLES: usize = 5;

fn playing_pcm(app: &App, entity: Entity) -> PcmAudio {
    let handle = &app
        .world()
        .get::<AudioPlayer<PcmAudio>>(entity)
        .expect("player")
        .0;
    app.world()
        .resource::<Assets<PcmAudio>>()
        .get(handle)
        .expect("decoded track")
        .clone()
}

fn set_state(app: &mut App, edit: impl FnOnce(&mut BgmPlaybackState)) {
    edit(&mut app.world_mut().resource_mut::<BgmPlaybackState>());
}

/// The zone track, decoded for [`PLAYED_SAMPLES`] samples by the source the device reads.
fn play_the_zone_track(install: &std::path::Path) -> App {
    for track in [ZONE_DAY_TRACK, BATTLE_TRACK, PARTY_BATTLE_TRACK] {
        write_pcm_track(install, track, &[0; 64]);
    }
    let mut app = bgm_app(install.to_path_buf());
    {
        let mut slots = app.world_mut().resource_mut::<BgmSlots>();
        slots.tracks[ZONE_DAY_SLOT as usize] = Some(ZONE_DAY_TRACK);
        slots.tracks[ZONE_NIGHT_SLOT as usize] = Some(ZONE_DAY_TRACK);
        slots.tracks[BATTLE_SOLO_SLOT as usize] = Some(BATTLE_TRACK);
        slots.tracks[BATTLE_PARTY_SLOT as usize] = Some(PARTY_BATTLE_TRACK);
        slots.tracks[FISHING_SLOT as usize] = Some(PARTY_BATTLE_TRACK);
        slots.tracks[RIDING_SLOT as usize] = Some(PARTY_BATTLE_TRACK);
    }
    let zone = await_bgm_entity(&mut app);
    let mut source = playing_pcm(&app, zone).decoder();
    for _ in 0..PLAYED_SAMPLES {
        source.next();
    }
    app
}

#[test]
fn the_zone_track_continues_from_the_engage_after_battle_or_fishing() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-resume-{}", std::process::id()));
    for fishing in [false, true] {
        let mut app = play_the_zone_track(&install);
        set_state(&mut app, |s| {
            s.engaged_solo = !fishing;
            s.fishing = fishing;
        });
        await_bgm_entity(&mut app);
        set_state(&mut app, |s| {
            s.engaged_solo = false;
            s.fishing = false;
        });
        app.update();
        let zone = await_bgm_entity(&mut app);
        assert_eq!(playing_pcm(&app, zone).start_sample, PLAYED_SAMPLES);
        let mute = *app.world().resource::<AudioMuteState>();
        assert_eq!(start_volume(&app, zone), mute.bgm_gain());
        assert!(app.world().get::<AudioFade>(zone).is_none(), "no fade-in");
    }

    let mut app = play_the_zone_track(&install);
    set_state(&mut app, |s| s.engaged_solo = true);
    app.update();
    assert!(app.world().resource::<BgmSlots>().active_entity.is_none());
    set_state(&mut app, |s| s.engaged_solo = false);
    let zone = await_bgm_entity(&mut app);
    assert_eq!(
        playing_pcm(&app, zone).start_sample,
        PLAYED_SAMPLES,
        "a disengage before the battle track starts"
    );
    std::fs::remove_dir_all(install).unwrap();
}

#[test]
fn the_zone_track_restarts_when_the_saved_position_is_dropped() {
    let install = std::env::temp_dir().join(format!("kuluu-bgm-restart-{}", std::process::id()));
    let engage: fn(&mut App) = |app| set_state(app, |s| s.engaged_solo = true);
    let cases: [(&str, fn(&mut App)); 4] = [
        ("night fell in battle", |app| {
            set_state(app, |s| s.is_night = true)
        }),
        ("the battle slot changed songs", |app| {
            set_state(app, |s| {
                s.engaged_solo = false;
                s.engaged_party = true;
            })
        }),
        ("a 0x05F arrived in battle", |app| {
            app.world_mut()
                .resource_mut::<EventLog>()
                .push(ViewerEvent::MusicChanged {
                    slot: RIDING_SLOT,
                    track_id: PARTY_BATTLE_TRACK,
                })
        }),
        ("the player mounted after battle", |app| {
            set_state(app, |s| {
                s.engaged_solo = false;
                s.mounted = true;
            })
        }),
    ];
    for (case, during_battle) in cases {
        let mut app = play_the_zone_track(&install);
        engage(&mut app);
        await_bgm_entity(&mut app);
        during_battle(&mut app);
        app.update();
        await_bgm_entity(&mut app);
        set_state(&mut app, |s| {
            s.engaged_solo = false;
            s.engaged_party = false;
            s.mounted = false;
        });
        app.update();
        let zone = await_bgm_entity(&mut app);
        assert_eq!(playing_pcm(&app, zone).start_sample, 0, "{case}");
    }
    std::fs::remove_dir_all(install).unwrap();
}
