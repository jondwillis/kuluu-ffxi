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
        (drain_music_events_system, apply_bgm_system).chain(),
    );
    app
}

fn change_music(app: &mut App, track_id: u16) {
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(ViewerEvent::MusicChanged { slot: 0, track_id });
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

/// An uncompressed mono track (ffxi-audio/src/header.rs `parse_bgw`).
fn write_pcm_track(install: &std::path::Path, track_id: u16, samples: &[i16]) {
    let mut bytes = vec![0u8; 48];
    bytes[..8].copy_from_slice(b"BGMStrea");
    bytes[0x0C..0x10].copy_from_slice(&1u32.to_le_bytes());
    bytes[0x18..0x1C].copy_from_slice(&(samples.len() as u32).to_le_bytes());
    bytes[0x1C..0x20].copy_from_slice(&(-1i32).to_le_bytes());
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
    assert_eq!(pcm.loop_start_sample, Some(0));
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
