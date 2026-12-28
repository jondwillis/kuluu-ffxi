//! Encodes and writes single screenshots on one thread, off the frame loop.
//!
//! One thread takes the jobs in the order the frames were read back, so files appear in that
//! order and the last request for a path wins. Each file is written under a temporary name and
//! renamed, so a reader that sees the path sees a complete image. A failed write is logged and
//! leaves the path as it was.
//!
//! At most [`QUEUE`] frames wait behind the one being written, because each holds a whole image.
//! When the queue is full the submitting frame waits for a slot: the frame stalls, but no
//! screenshot is lost. The queue is drained before the client exits.
//!
//! The player's album captures run on the same thread, so their names follow capture order.
//!
//! `capture_burst` frames have their own writers in [`super::capture_burst`].

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SendError, SyncSender, TrySendError};
use std::thread::JoinHandle;

use bevy::prelude::*;
use bevy::render::view::screenshot::ScreenshotCaptured;

use crate::view_native::qos::{classify_current_thread, ThreadClass};

const QUEUE: usize = 8;

type Job = Box<dyn FnOnce() + Send>;

/// Without a thread (it failed to start, or the queue was flushed) jobs run on the caller.
#[derive(Resource)]
pub(in crate::view_native) struct ScreenshotWriter {
    queue: Option<SyncSender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Default for ScreenshotWriter {
    fn default() -> Self {
        let (queue, jobs) = mpsc::sync_channel::<Job>(QUEUE);
        let spawned = std::thread::Builder::new()
            .name("screenshot writer".into())
            .spawn(move || {
                classify_current_thread(ThreadClass::AsyncCompute);
                for job in jobs {
                    // One image that cannot be encoded must not drop the frames behind it.
                    if std::panic::catch_unwind(AssertUnwindSafe(job)).is_err() {
                        tracing::error!("a screenshot was lost: its encoder panicked");
                    }
                }
            });
        match spawned {
            Ok(thread) => Self {
                queue: Some(queue),
                thread: Some(thread),
            },
            Err(error) => {
                tracing::error!(%error, "screenshot writer failed to start");
                Self {
                    queue: None,
                    thread: None,
                }
            }
        }
    }
}

impl ScreenshotWriter {
    pub(in crate::view_native) fn submit(&self, job: impl FnOnce() + Send + 'static) {
        let job: Job = Box::new(job);
        let Some(queue) = &self.queue else {
            job();
            return;
        };
        match queue.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job)) => {
                tracing::warn!(
                    limit = QUEUE,
                    "screenshot queue full: the frame waits for the writer"
                );
                if let Err(SendError(job)) = queue.send(job) {
                    job();
                }
            }
            Err(TrySendError::Disconnected(job)) => job(),
        }
    }

    /// Finish every queued write and end the thread.
    #[allow(
        clippy::disallowed_methods,
        reason = "Only the exit path waits here; a process exit must not drop a queued file."
    )]
    fn flush(&mut self) {
        self.queue = None;
        if let Some(thread) = self.thread.take() {
            if thread.join().is_err() {
                tracing::error!("screenshot writer panicked");
            }
        }
    }
}

impl Drop for ScreenshotWriter {
    fn drop(&mut self) {
        self.flush();
    }
}

/// Observer for one screenshot entity: queue the frame for `path`.
pub(super) fn save_off_thread(
    path: PathBuf,
) -> impl FnMut(On<ScreenshotCaptured>, Res<ScreenshotWriter>) {
    move |captured, writer| {
        let image = captured.image.clone();
        let path = path.clone();
        writer.submit(move || match write_image(&path, image) {
            Ok(()) => tracing::info!("Screenshot saved to {}", path.display()),
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "Cannot save screenshot")
            }
        });
    }
}

/// The format follows the extension of `path`. Alpha is dropped: it can carry brightness.
fn write_image(path: &Path, image: Image) -> Result<(), String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let format = image::ImageFormat::from_path(path).map_err(|e| e.to_string())?;
    let pixels = image
        .try_into_dynamic()
        .map_err(|e| e.to_string())?
        .to_rgb8();
    let mut partial = path.as_os_str().to_owned();
    partial.push(format!(
        ".{}-{}.partial",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let partial = PathBuf::from(partial);
    let written = pixels
        .save_with_format(&partial, format)
        .map_err(|e| e.to_string())
        .and_then(|()| std::fs::rename(&partial, path).map_err(|e| e.to_string()));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn flush_on_exit(mut exits: MessageReader<AppExit>, mut writer: ResMut<ScreenshotWriter>) {
    if exits.read().next().is_some() {
        writer.flush();
    }
}

pub(super) fn configure(app: &mut App) {
    app.init_resource::<ScreenshotWriter>()
        .add_systems(Last, flush_on_exit.in_set(bevy::app::OnAppExitSystems));
}

#[cfg(test)]
mod tests {
    use super::super::provenance::spawn_capture;
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::Screenshot;
    use bevy::window::WindowRef;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    fn frame(rgba: [u8; 4]) -> Image {
        Image::new_fill(
            Extent3d {
                width: 2,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }

    fn pixel(path: &Path) -> [u8; 3] {
        image::open(path).unwrap().to_rgb8().get_pixel(0, 0).0
    }

    fn capture(app: &mut App, path: PathBuf, rgba: [u8; 4]) {
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                spawn_capture(
                    &mut commands,
                    RenderTarget::Window(WindowRef::Primary),
                    path.clone(),
                    None,
                );
            })
            .unwrap();
        let entity = app
            .world_mut()
            .query_filtered::<Entity, With<Screenshot>>()
            .single(app.world())
            .unwrap();
        app.world_mut().trigger(ScreenshotCaptured {
            entity,
            image: frame(rgba),
        });
        app.world_mut().despawn(entity);
    }

    fn writer_app() -> App {
        let mut app = App::new();
        configure(&mut app);
        app
    }

    /// Occupy the writer until the returned sender sends or drops.
    fn hold(app: &App) -> mpsc::Sender<()> {
        let (release, gate) = mpsc::channel::<()>();
        app.world().resource::<ScreenshotWriter>().submit(move || {
            let _ = gate.recv();
        });
        release
    }

    #[test]
    fn a_capture_returns_before_its_file_and_an_exit_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        let mut app = writer_app();
        let release = hold(&app);
        capture(&mut app, path.clone(), [30, 60, 90, 0]);
        assert!(!path.exists(), "the observer must not write on its own");
        release.send(()).unwrap();
        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert_eq!(pixel(&path), [30, 60, 90]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let late = dir.path().join("late.png");
        capture(&mut app, late.clone(), [1, 2, 3, 255]);
        assert_eq!(pixel(&late), [1, 2, 3]);
    }

    #[test]
    fn writes_finish_in_capture_order_and_the_last_one_wins_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        let mut app = writer_app();
        let release = hold(&app);
        let seen = Arc::new(Mutex::new(Vec::new()));
        for red in [10, 20] {
            capture(&mut app, path.clone(), [red, 0, 0, 255]);
            let (seen, path) = (seen.clone(), path.clone());
            app.world()
                .resource::<ScreenshotWriter>()
                .submit(move || seen.lock().unwrap().push(pixel(&path)[0]));
        }
        release.send(()).unwrap();
        app.world_mut().resource_mut::<ScreenshotWriter>().flush();
        assert_eq!(*seen.lock().unwrap(), [10, 20]);
        assert_eq!(pixel(&path), [20, 0, 0]);
    }

    #[test]
    fn a_failed_write_leaves_no_file_and_the_writer_keeps_going() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("absent").join("shot.png");
        let unsupported = dir.path().join("shot.unsupported_format");
        // A directory at the target path fails the rename, after the encode succeeds.
        let taken = dir.path().join("taken.png");
        std::fs::create_dir(&taken).unwrap();
        assert!(write_image(&missing, frame([0; 4])).is_err());
        assert!(write_image(&unsupported, frame([0; 4])).is_err());
        assert!(write_image(&taken, frame([0; 4])).is_err());

        let next = dir.path().join("next.png");
        let mut app = writer_app();
        capture(&mut app, missing.clone(), [0; 4]);
        capture(&mut app, next.clone(), [4, 5, 6, 255]);
        app.world_mut().resource_mut::<ScreenshotWriter>().flush();
        assert!(!missing.exists());
        assert_eq!(pixel(&next), [4, 5, 6]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_panic_in_one_job_keeps_the_jobs_behind_it() {
        let mut app = writer_app();
        let release = hold(&app);
        let done = Arc::new(Mutex::new(0));
        let writer = app.world().resource::<ScreenshotWriter>();
        writer.submit(|| panic!("test: an encoder fault"));
        let counted = done.clone();
        writer.submit(move || *counted.lock().unwrap() += 1);
        release.send(()).unwrap();
        app.world_mut().resource_mut::<ScreenshotWriter>().flush();
        assert_eq!(*done.lock().unwrap(), 1);
    }

    #[test]
    fn a_full_queue_keeps_every_job() {
        let app = writer_app();
        let release = hold(&app);
        let done = Arc::new(Mutex::new(0));
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release.send(()).unwrap();
        });
        let jobs = QUEUE + 3;
        for _ in 0..jobs {
            let done = done.clone();
            app.world()
                .resource::<ScreenshotWriter>()
                .submit(move || *done.lock().unwrap() += 1);
        }
        drop(app);
        releaser.join().unwrap();
        assert_eq!(*done.lock().unwrap(), jobs);
    }
}
