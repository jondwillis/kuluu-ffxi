//! The baseline player screenshot action.
//!
//! One owner for the PrintScreen key and pad button. Input resolution writes a
//! [`PlayerScreenshotRequest`]. This plugin admits it only while the windows
//! are hidden, sends the rendered frame to the [`ScreenshotAlbumWriter`] on the
//! screenshot writer thread, and publishes a [`PlayerScreenshotResult`] after
//! the disk write. Chat prints
//! that result once. With windows visible the reference writes nothing and
//! prints nothing, so the request is dropped.
//!
//! Host PNG captures (`/screenshot`, key-drive, socket) stay with
//! `CaptureFacilitiesPlugin` and are unaffected.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};

use bevy::camera::RenderTarget;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud_hide::HudHidden;
use kuluu_render::SceneState;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{CommandFeedback, ERROR_MESSAGE_CHAT_MODE, NOTICE_MESSAGE_CHAT_MODE};
use super::screenshot::{ScreenshotRequest, ScreenshotWriter};
use super::screenshot_album::{ScreenshotAlbumWriter, ALBUM_CAPACITY};
use super::{AppPhase, DatRootRes};

/// The player pressed the screenshot action. Written after input resolution.
#[derive(Message, Debug, Clone, Copy)]
pub struct PlayerScreenshotRequest;

/// The disk outcome of one admitted player screenshot.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerScreenshotResult {
    /// Written; `count` is the album count to report.
    Saved { count: u32 },
    /// Nothing was written. The reference gives one line for every cause.
    Failed,
}

pub const SAVED_TEXT_PREFIX: &str = "Screenshot saved.";
pub const FAILED_TEXT: &str = "Cannot save screenshot.";

/// The chat line a result prints: mode 121 on success, mode 123 on failure.
pub fn result_feedback(result: PlayerScreenshotResult) -> CommandFeedback {
    match result {
        PlayerScreenshotResult::Saved { count } => CommandFeedback::ModeLine {
            log_mode: NOTICE_MESSAGE_CHAT_MODE,
            text: format!("{SAVED_TEXT_PREFIX} ({count}/{ALBUM_CAPACITY})"),
        },
        PlayerScreenshotResult::Failed => CommandFeedback::ModeLine {
            log_mode: ERROR_MESSAGE_CHAT_MODE,
            text: FAILED_TEXT.to_owned(),
        },
    }
}

/// Folder under the install's parent that holds the account album.
const ALBUM_SUBPATH: [&str; 5] = ["PlayOnlineViewer", "pub", "home00", "open", "ScreenShots"];
const ALBUM_GAME_FOLDER: &str = "FinalFantasyXI";

/// The absolute album folder: an explicit override, else the folder the
/// reference uses beside the game install. `None` when neither is known.
pub fn album_dir(override_dir: Option<PathBuf>, install_root: Option<&Path>) -> Option<PathBuf> {
    let dir = override_dir.or_else(|| {
        let mut dir = install_root?.parent()?.to_path_buf();
        dir.extend(ALBUM_SUBPATH);
        dir.push(ALBUM_GAME_FOLDER);
        Some(dir)
    })?;
    std::path::absolute(dir).ok()
}

/// Drops a request unless windows are hidden, then asks for the rendered frame.
fn admit_player_screenshot(
    mut requests: MessageReader<PlayerScreenshotRequest>,
    hidden: Res<HudHidden>,
    scene: Option<Res<SceneState>>,
    mut captures: MessageWriter<ScreenshotRequest>,
    mut sounds: AlbumSounds,
) {
    for PlayerScreenshotRequest in requests.read() {
        if !hidden.any() {
            continue;
        }
        let character = scene
            .as_ref()
            .and_then(|scene| scene.snapshot.char_name.clone())
            .unwrap_or_default();
        captures.write(ScreenshotRequest::player_album(character));
        sounds.play(|table| table.screenshot);
    }
}

/// The cues of the key and of a refused save. Silent without the sound owner.
#[derive(SystemParam)]
struct AlbumSounds<'w> {
    table: Option<Res<'w, SystemSfxTable>>,
    sfx: Option<MessageWriter<'w, SfxEvent>>,
}

impl AlbumSounds<'_> {
    fn play(&mut self, pick: fn(&SystemSfxTable) -> Option<u32>) {
        let se_id = self.table.as_deref().and_then(pick);
        if let (Some(sfx), Some(se_id)) = (self.sfx.as_mut(), se_id) {
            sfx.write(SfxEvent::new(se_id));
        }
    }
}

/// Outcomes on their way back from the screenshot writer thread.
#[derive(Resource)]
struct AlbumResults {
    sender: Sender<PlayerScreenshotResult>,
    receiver: Mutex<Receiver<PlayerScreenshotResult>>,
}

impl Default for AlbumResults {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender,
            receiver: Mutex::new(receiver),
        }
    }
}

/// Starts a capture whose frame goes to the album writer on completion.
pub(super) fn spawn_album_capture(
    commands: &mut Commands,
    target: RenderTarget,
    character: String,
) {
    commands.spawn(Screenshot(target)).observe(
        move |event: On<ScreenshotCaptured>,
              album: Option<Res<ScreenshotAlbumWriter>>,
              thread: Option<Res<ScreenshotWriter>>,
              results: Res<AlbumResults>| {
            let album = album.as_deref().cloned();
            let character = character.clone();
            let at = chrono::Local::now().naive_local();
            let frame = event.image.clone();
            let results = results.sender.clone();
            let job = move || {
                let result = album.map_or(PlayerScreenshotResult::Failed, |album| {
                    commit_frame(&album, &character, at, frame)
                });
                // The receiver is gone only while the client exits.
                let _ = results.send(result);
            };
            match thread {
                Some(thread) => thread.submit(job),
                None => job(),
            }
        },
    );
}

fn commit_frame(
    writer: &ScreenshotAlbumWriter,
    character: &str,
    at: chrono::NaiveDateTime,
    frame: Image,
) -> PlayerScreenshotResult {
    let outcome = frame
        .try_into_dynamic()
        .map_err(|error| tracing::warn!(%error, "album capture frame is not encodable"))
        .ok()
        .and_then(|frame| {
            writer
                .commit(character, at, &frame)
                .map_err(|error| tracing::warn!(?error, "album capture not saved"))
                .ok()
        });
    outcome.map_or(PlayerScreenshotResult::Failed, |count| {
        PlayerScreenshotResult::Saved { count }
    })
}

/// Publishes each outcome after its file is complete. It runs outside a session
/// too, so a file finished after a logout prints no line at the next login.
fn collect_album_results(
    outbox: Res<AlbumResults>,
    mut results: MessageWriter<PlayerScreenshotResult>,
) {
    let receiver = outbox
        .receiver
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    results.write_batch(receiver.try_iter());
}

fn present_result(
    mut results: MessageReader<PlayerScreenshotResult>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut sounds: AlbumSounds,
) {
    for result in results.read() {
        if matches!(result, PlayerScreenshotResult::Failed) {
            sounds.play(|table| table.ui_menu_error);
        }
        feedback.write(CommandFeedbackEmitted(result_feedback(*result)));
    }
}

/// Resolves the album folder once the install is known. An environment
/// override wins; an explicit writer inserted by the host is kept.
fn configure_album(
    root: Res<DatRootRes>,
    writer: Option<Res<ScreenshotAlbumWriter>>,
    mut commands: Commands,
) {
    if writer.is_some() && !root.is_changed() {
        return;
    }
    let override_dir = std::env::var_os("KULUU_SCREENSHOT_ALBUM_DIR").map(PathBuf::from);
    let install = root.get().map(|root| root.root().to_path_buf());
    if let Some(dir) = album_dir(override_dir, install.as_deref()) {
        commands.insert_resource(match writer {
            Some(writer) => writer.moved_to(dir),
            None => ScreenshotAlbumWriter::new(dir),
        });
    }
}

/// Baseline owner of the player screenshot action.
pub struct PlayerScreenshotPlugin;

impl Plugin for PlayerScreenshotPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlayerScreenshotRequest>()
            .add_message::<PlayerScreenshotResult>()
            .add_message::<ScreenshotRequest>()
            .add_message::<CommandFeedbackEmitted>()
            .init_resource::<AlbumResults>()
            .add_systems(Update, collect_album_results.before(present_result))
            .add_systems(
                Update,
                (
                    configure_album.run_if(resource_exists::<DatRootRes>),
                    admit_player_screenshot
                        .after(super::input::handle_input_system)
                        .before(super::screenshot::process_screenshot_requests),
                    present_result.before(CommandFeedbackSet),
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::screenshot_album::AlbumError;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::window::WindowRef;
    use image::DynamicImage;

    fn line(result: PlayerScreenshotResult) -> (u8, String) {
        match result_feedback(result) {
            CommandFeedback::ModeLine { log_mode, text } => (log_mode, text),
            other => panic!("unexpected feedback {other:?}"),
        }
    }

    #[test]
    fn success_prints_mode_121_with_the_album_count() {
        assert_eq!(
            line(PlayerScreenshotResult::Saved { count: 1 }),
            (121, "Screenshot saved. (1/200)".to_owned())
        );
        assert_eq!(
            line(PlayerScreenshotResult::Saved { count: 200 }).1,
            "Screenshot saved. (200/200)"
        );
    }

    #[test]
    fn failure_prints_mode_123_cannot_save() {
        assert_eq!(
            line(PlayerScreenshotResult::Failed),
            (123, "Cannot save screenshot.".to_owned())
        );
    }

    #[test]
    fn the_album_folder_resolves_to_an_absolute_path() {
        let beside = album_dir(
            None,
            Some(Path::new("/games/PlayOnline/SquareEnix/FINAL FANTASY XI")),
        )
        .unwrap();
        assert!(beside.is_absolute());
        assert!(beside.ends_with("PlayOnlineViewer/pub/home00/open/ScreenShots/FinalFantasyXI"));
        let explicit = album_dir(Some("/tmp/album".into()), None).unwrap();
        assert_eq!(explicit, Path::new("/tmp/album"));
        assert!(album_dir(None, None).is_none());
        assert!(album_dir(Some("relative/album".into()), None)
            .unwrap()
            .is_absolute());
    }

    fn frame() -> Image {
        Image::new_fill(
            bevy::render::render_resource::Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            &[10, 20, 30, 255],
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        )
    }

    fn written(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, Iterator::count)
    }

    /// The condition sequence the reference showed: each failure is one
    /// failed result with the count untouched; the next press after the
    /// condition clears saves.
    #[test]
    fn every_failure_reports_once_and_the_next_press_recovers() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("FinalFantasyXI");
        let writer = ScreenshotAlbumWriter::new(dir.clone());
        let at = chrono::NaiveDate::from_ymd_opt(2024, 1, 2)
            .and_then(|date| date.and_hms_opt(3, 4, 5))
            .unwrap();
        let press = || commit_frame(&writer, "Surveyfivn", at, frame());

        // Missing folder: fails, and the folder is not created.
        assert_eq!(press(), PlayerScreenshotResult::Failed);
        assert!(!dir.exists());
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(press(), PlayerScreenshotResult::Saved { count: 1 });

        // A file where the folder belongs.
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::write(&dir, b"x").unwrap();
        assert_eq!(press(), PlayerScreenshotResult::Failed);
        std::fs::remove_file(&dir).unwrap();
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(press(), PlayerScreenshotResult::Saved { count: 1 });

        // The last save took this name. A directory on it makes the press fail
        // and writes nothing else; once it clears, the same press saves.
        let occupied = dir.join(ScreenshotAlbumWriter::file_name("Surveyfivn", at, false));
        std::fs::remove_file(&occupied).unwrap();
        std::fs::create_dir(&occupied).unwrap();
        let before = written(&dir);
        assert_eq!(press(), PlayerScreenshotResult::Failed);
        assert_eq!(written(&dir), before);
        std::fs::remove_dir(&occupied).unwrap();
        assert!(matches!(press(), PlayerScreenshotResult::Saved { .. }));
    }

    #[test]
    fn a_full_album_reports_a_failure_and_resumes_after_a_slot_frees() {
        let root = tempfile::tempdir().unwrap();
        let writer = ScreenshotAlbumWriter::new(root.path().to_path_buf());
        for n in 0..199 {
            std::fs::write(root.path().join(format!("old{n}.jpg")), b"x").unwrap();
        }
        assert_eq!(
            commit_frame(&writer, "Sur", chrono::Local::now().naive_local(), frame()),
            PlayerScreenshotResult::Saved { count: 200 }
        );
        assert_eq!(
            commit_frame(&writer, "Sur", chrono::Local::now().naive_local(), frame()),
            PlayerScreenshotResult::Failed
        );
        std::fs::remove_file(root.path().join("old0.jpg")).unwrap();
        assert_eq!(
            commit_frame(&writer, "Sur", chrono::Local::now().naive_local(), frame()),
            PlayerScreenshotResult::Saved { count: 200 }
        );
        let _ = (AlbumError::Full, DynamicImage::new_rgb8(1, 1));
    }

    fn admission_app(hidden: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlayerScreenshotRequest>()
            .add_message::<ScreenshotRequest>()
            .insert_resource(HudHidden {
                manual: hidden,
                ..default()
            })
            .add_systems(Update, admit_player_screenshot);
        app
    }

    fn admitted(app: &mut App) -> Vec<ScreenshotRequest> {
        app.world_mut().write_message(PlayerScreenshotRequest);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<ScreenshotRequest>>()
            .drain()
            .collect()
    }

    #[test]
    fn the_key_sounds_only_while_the_windows_are_hidden() {
        for (hidden, expected) in [(true, vec![16]), (false, vec![])] {
            let mut app = admission_app(hidden);
            app.add_message::<SfxEvent>()
                .insert_resource(SystemSfxTable::reference_baseline());
            admitted(&mut app);
            let heard: Vec<u32> = app
                .world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect();
            assert_eq!(heard, expected);
        }
    }

    #[test]
    fn only_a_failed_save_plays_the_error_cue() {
        let mut app = App::new();
        app.add_message::<PlayerScreenshotResult>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .add_systems(Update, present_result);
        for (result, expected) in [
            (PlayerScreenshotResult::Saved { count: 1 }, vec![]),
            (PlayerScreenshotResult::Failed, vec![4]),
        ] {
            app.world_mut().write_message(result);
            app.update();
            let heard: Vec<u32> = app
                .world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect();
            assert_eq!(heard, expected);
        }
    }

    #[test]
    fn a_visible_hud_admits_nothing() {
        assert!(admitted(&mut admission_app(false)).is_empty());
    }

    #[test]
    fn hidden_windows_admit_one_album_capture() {
        let requests = admitted(&mut admission_app(true));
        assert_eq!(requests.len(), 1);
        assert!(requests[0].path.as_os_str().is_empty());
    }

    #[test]
    fn results_follow_their_files_and_captures_keep_their_order() {
        const DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);
        let root = tempfile::tempdir().unwrap();
        let mut app = App::new();
        app.init_resource::<ScreenshotWriter>()
            .init_resource::<AlbumResults>()
            .insert_resource(ScreenshotAlbumWriter::new(root.path().to_path_buf()))
            .add_message::<PlayerScreenshotResult>()
            .add_systems(Update, collect_album_results);
        let (release, gate) = mpsc::channel::<()>();
        app.world().resource::<ScreenshotWriter>().submit(move || {
            let _ = gate.recv();
        });
        for _ in 0..2 {
            app.world_mut()
                .run_system_once(|mut commands: Commands| {
                    spawn_album_capture(
                        &mut commands,
                        RenderTarget::Window(WindowRef::Primary),
                        "Sur".to_owned(),
                    );
                })
                .unwrap();
        }
        let captures: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .iter(app.world())
            .collect();
        for entity in captures {
            app.world_mut().trigger(ScreenshotCaptured {
                entity,
                image: frame(),
            });
        }
        app.update();
        assert_eq!(written(root.path()), 0, "the frame loop must not write");
        assert!(app
            .world()
            .resource::<Messages<PlayerScreenshotResult>>()
            .is_empty());

        release.send(()).unwrap();
        let started = std::time::Instant::now();
        let mut saved = Vec::new();
        while saved.len() < 2 {
            app.update();
            saved.extend(
                app.world_mut()
                    .resource_mut::<Messages<PlayerScreenshotResult>>()
                    .drain(),
            );
            assert!(started.elapsed() < DEADLINE, "no result");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(
            saved,
            [
                PlayerScreenshotResult::Saved { count: 1 },
                PlayerScreenshotResult::Saved { count: 2 },
            ]
        );
        assert_eq!(written(root.path()), 2);
    }

    #[test]
    fn results_reach_chat_once() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<PlayerScreenshotResult>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(Update, present_result);
        app.world_mut()
            .write_message(PlayerScreenshotResult::Failed);
        app.update();
        app.update();
        let emitted: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .collect();
        assert_eq!(emitted.len(), 1);
    }
}
