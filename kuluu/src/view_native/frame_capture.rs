//! Bounded host capture for frame-sized visual failures.
//! Select a new absolute directory with `KULUU_FRAME_CAPTURE_DIR`.
//! Frame and warmup limits use `KULUU_FRAME_CAPTURE_FRAMES` and `KULUU_FRAME_CAPTURE_WARMUP`.
//! Completion receipts appear only after raw RGBA output is complete.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::tasks::IoTaskPool;

use super::AppPhase;

/// Host-only capture configuration. The output directory must not exist.
#[derive(Clone, Debug)]
pub struct FrameSequenceConfig {
    pub directory: PathBuf,
    pub frames: u32,
    pub warmup_frames: u32,
}

impl FrameSequenceConfig {
    fn validate(&self) -> Result<(), &'static str> {
        if !self.directory.is_absolute() {
            return Err("capture directory must be absolute");
        }
        if !(1..=240).contains(&self.frames) || self.warmup_frames > 1800 {
            return Err("capture requires 1..240 frames and at most 1800 warmup frames");
        }
        Ok(())
    }
}

/// Optional screenshot admission on consecutive application frames, without retargeting cameras.
#[derive(Default)]
pub struct FrameSequenceCapturePlugin {
    pub config: Option<FrameSequenceConfig>,
}

impl FrameSequenceCapturePlugin {
    pub fn from_environment() -> Self {
        let Some(directory) = std::env::var_os("KULUU_FRAME_CAPTURE_DIR") else {
            return Self::default();
        };
        let parse = |key: &str, default| -> Result<u32, String> {
            match std::env::var(key) {
                Ok(value) => value.parse().map_err(|_| format!("invalid {key}")),
                Err(std::env::VarError::NotPresent) => Ok(default),
                Err(error) => Err(error.to_string()),
            }
        };
        let config = (|| {
            let config = FrameSequenceConfig {
                directory: directory.into(),
                frames: parse("KULUU_FRAME_CAPTURE_FRAMES", 180)?,
                warmup_frames: parse("KULUU_FRAME_CAPTURE_WARMUP", 360)?,
            };
            config.validate().map_err(str::to_owned)?;
            Ok::<_, String>(config)
        })();
        match config {
            Ok(config) => Self {
                config: Some(config),
            },
            Err(error) => {
                tracing::warn!(%error, "frame capture disabled");
                Self::default()
            }
        }
    }
}

impl Plugin for FrameSequenceCapturePlugin {
    fn build(&self, app: &mut App) {
        let config = self.config.clone().filter(|config| {
            if let Err(error) = config.validate() {
                tracing::warn!(error, "frame capture disabled");
                false
            } else {
                true
            }
        });
        app.insert_resource(SequenceState {
            warmup: config.as_ref().map_or(0, |config| config.warmup_frames),
            config,
            ..default()
        })
        .add_systems(Update, admit_frame.run_if(in_state(AppPhase::InGame)))
        .add_systems(OnExit(AppPhase::InGame), cancel_sequence);
    }
}

#[derive(Resource, Default)]
struct SequenceState {
    config: Option<FrameSequenceConfig>,
    warmup: u32,
    next: u32,
    directory_created: bool,
    origin: Option<Instant>,
    terminal: bool,
    in_flight: Arc<AtomicU32>,
}

#[derive(Component)]
struct SequenceCapture;

struct AdmissionPermit(Arc<AtomicU32>);

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn cancel_sequence(
    mut state: ResMut<SequenceState>,
    pending: Query<Entity, With<SequenceCapture>>,
    mut commands: Commands,
) {
    state.terminal = true;
    for entity in &pending {
        commands.entity(entity).try_despawn();
    }
}

fn admit_frame(
    mut state: ResMut<SequenceState>,
    frame: Option<Res<FrameCount>>,
    mut commands: Commands,
) {
    if state.terminal || state.config.is_none() {
        return;
    }
    let Some(frame) = frame else {
        tracing::warn!("frame capture disabled: missing FrameCount provider");
        state.terminal = true;
        return;
    };
    if state.warmup > 0 {
        state.warmup -= 1;
        return;
    }
    // Missing readbacks or slow publication must fail the sequence instead of growing its queue.
    if state.in_flight.load(Ordering::Acquire) >= 8 {
        tracing::warn!("frame capture stopped: eight admissions remain unfinished");
        state.terminal = true;
        return;
    }
    let config = state.config.as_ref().unwrap().clone();
    if !state.directory_created {
        if let Err(error) = std::fs::create_dir(&config.directory) {
            tracing::warn!(%error, "frame capture directory rejected");
            state.terminal = true;
            return;
        }
        state.directory_created = true;
        state.origin = Some(Instant::now());
    }
    let ordinal = state.next;
    state.next += 1;
    state.terminal = state.next == config.frames;
    let admission_frame = frame.0;
    let origin = state.origin.unwrap();
    let admission_seconds = origin.elapsed().as_secs_f64();
    state.in_flight.fetch_add(1, Ordering::AcqRel);
    let mut permit = Some(AdmissionPermit(state.in_flight.clone()));
    commands
        .spawn((Screenshot::primary_window(), SequenceCapture))
        .observe(
            move |capture: On<ScreenshotCaptured>, receipt_frame: Res<FrameCount>| {
                let Some(permit) = permit.take() else {
                    tracing::error!(ordinal, "duplicate frame capture completion ignored");
                    return;
                };
                let image = capture.image.clone();
                let directory = config.directory.clone();
                let receipt_frame = receipt_frame.0;
                let receipt_seconds = origin.elapsed().as_secs_f64();
                // Convert and publish completed readbacks outside the frame schedule.
                IoTaskPool::get()
                    .spawn(async move {
                        let _permit = permit;
                        let result =
                            (|| -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                                let rgba = image.try_into_dynamic()?.to_rgba8();
                                let receipt = FrameReceipt {
                                    ordinal,
                                    admission_frame,
                                    receipt_frame,
                                    admission_seconds,
                                    receipt_seconds,
                                    width: rgba.width(),
                                    height: rgba.height(),
                                    format: "rgba8",
                                    bytes: rgba.len(),
                                };
                                publish_frame(&directory, &receipt, rgba.as_raw())?;
                                Ok(())
                            })();
                        if let Err(error) = result {
                            tracing::error!(%error, ordinal, "frame capture publication failed");
                        }
                    })
                    .detach();
            },
        );
}

#[derive(serde::Serialize)]
struct FrameReceipt {
    ordinal: u32,
    admission_frame: u32,
    receipt_frame: u32,
    admission_seconds: f64,
    receipt_seconds: f64,
    width: u32,
    height: u32,
    format: &'static str,
    bytes: usize,
}

fn publish_frame(
    directory: &std::path::Path,
    receipt: &FrameReceipt,
    rgba: &[u8],
) -> std::io::Result<()> {
    let expected = (receipt.width as usize)
        .checked_mul(receipt.height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    if expected != Some(rgba.len()) || receipt.bytes != rgba.len() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid RGBA byte count",
        ));
    }
    let stem = format!("frame-{:04}", receipt.ordinal);
    let raw = directory.join(format!("{stem}.rgba"));
    let metadata = directory.join(format!("{stem}.json"));
    if raw.exists() || metadata.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "frame already published",
        ));
    }
    let pending = directory.join(format!("{stem}.rgba.partial"));
    write_new(&pending, rgba)?;
    std::fs::rename(&pending, raw)?;
    let pending = directory.join(format!("{stem}.json.partial"));
    write_new(&pending, &serde_json::to_vec(receipt)?)?;
    std::fs::rename(pending, metadata)
}

fn write_new(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::diagnostic::FrameCountPlugin;
    use bevy::state::app::StatesPlugin;
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    fn output() -> PathBuf {
        std::env::temp_dir().join(format!(
            "kuluu-frame-capture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn app(config: Option<FrameSequenceConfig>) -> App {
        let mut app = App::new();
        app.add_plugins((StatesPlugin, FrameCountPlugin))
            .init_state::<AppPhase>()
            .add_plugins(FrameSequenceCapturePlugin { config });
        app
    }

    fn enter(app: &mut App) {
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
    }

    #[test]
    fn bounded_sequence_waits_and_stops_without_rearming_after_exit() {
        let directory = output();
        let mut app = app(Some(FrameSequenceConfig {
            directory: directory.clone(),
            frames: 3,
            warmup_frames: 2,
        }));
        app.update();
        assert!(!directory.exists());
        enter(&mut app);
        for _ in 0..2 {
            app.update();
        }
        assert!(!directory.exists());
        for expected in 1..=3 {
            app.update();
            assert_eq!(
                app.world_mut()
                    .query::<&Screenshot>()
                    .iter(app.world())
                    .count(),
                expected
            );
        }
        app.update();
        assert_eq!(app.world().resource::<SequenceState>().next, 3);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        enter(&mut app);
        app.update();
        assert_eq!(app.world().resource::<SequenceState>().next, 3);
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn exit_cancels_incomplete_admissions() {
        let directory = output();
        let mut app = app(Some(FrameSequenceConfig {
            directory: directory.clone(),
            frames: 8,
            warmup_frames: 0,
        }));
        enter(&mut app);
        app.update();
        assert_eq!(app.world().resource::<SequenceState>().next, 1);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        enter(&mut app);
        app.update();
        assert_eq!(app.world().resource::<SequenceState>().next, 1);
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn disabled_and_existing_directory_never_admit() {
        let mut disabled = app(None);
        enter(&mut disabled);
        disabled.update();
        assert_eq!(
            disabled
                .world_mut()
                .query::<&Screenshot>()
                .iter(disabled.world())
                .count(),
            0
        );
        let directory = output();
        std::fs::create_dir(&directory).unwrap();
        let mut app = app(Some(FrameSequenceConfig {
            directory: directory.clone(),
            frames: 3,
            warmup_frames: 0,
        }));
        enter(&mut app);
        app.update();
        assert_eq!(app.world().resource::<SequenceState>().next, 0);
        assert!(app.world().resource::<SequenceState>().terminal);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn invalid_configuration_and_completed_publication() {
        let directory = output();
        for (frames, warmup) in [(0, 0), (241, 0), (1, 1801)] {
            assert!(FrameSequenceConfig {
                directory: directory.clone(),
                frames,
                warmup_frames: warmup
            }
            .validate()
            .is_err());
        }
        assert!(FrameSequenceConfig {
            directory: "relative".into(),
            frames: 1,
            warmup_frames: 0
        }
        .validate()
        .is_err());
        std::fs::create_dir(&directory).unwrap();
        let sample = FrameReceipt {
            ordinal: 0,
            admission_frame: 17,
            receipt_frame: 20,
            admission_seconds: 0.0,
            receipt_seconds: 0.1,
            width: 2,
            height: 1,
            format: "rgba8",
            bytes: 8,
        };
        publish_frame(&directory, &sample, &[255; 8]).unwrap();
        assert_eq!(
            publish_frame(&directory, &sample, &[0; 8])
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            std::fs::read(directory.join("frame-0000.rgba")).unwrap(),
            vec![255; 8]
        );
        let receipt: serde_json::Value =
            serde_json::from_slice(&std::fs::read(directory.join("frame-0000.json")).unwrap())
                .unwrap();
        assert_eq!(receipt["admission_frame"], 17);
        assert_eq!(receipt["receipt_frame"], 20);
        assert_eq!(receipt["bytes"], 8);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 2);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn missing_frame_provider_disables_capture_without_output() {
        let directory = output();
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins(FrameSequenceCapturePlugin {
                config: Some(FrameSequenceConfig {
                    directory: directory.clone(),
                    frames: 1,
                    warmup_frames: 0,
                }),
            });
        enter(&mut app);
        app.update();
        assert!(app.world().resource::<SequenceState>().terminal);
        assert!(!directory.exists());
    }

    #[test]
    fn failed_output_never_publishes_a_completion_receipt() {
        let directory = output();
        std::fs::create_dir(&directory).unwrap();
        let sample = FrameReceipt {
            ordinal: 0,
            admission_frame: 1,
            receipt_frame: 2,
            admission_seconds: 0.0,
            receipt_seconds: 0.1,
            width: 2,
            height: 1,
            format: "rgba8",
            bytes: 8,
        };
        assert!(publish_frame(&directory, &sample, &[0; 4]).is_err());
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
        std::fs::create_dir(directory.join("frame-0000.json.partial")).unwrap();
        assert!(publish_frame(&directory, &sample, &[255; 8]).is_err());
        assert!(!directory.join("frame-0000.json").exists());
        assert_eq!(
            std::fs::read(directory.join("frame-0000.rgba")).unwrap(),
            vec![255; 8]
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn stalled_readbacks_abort_without_skipping_or_growing_the_queue() {
        let directory = output();
        let mut app = app(Some(FrameSequenceConfig {
            directory: directory.clone(),
            frames: 20,
            warmup_frames: 0,
        }));
        enter(&mut app);
        for _ in 0..12 {
            app.update();
        }
        let state = app.world().resource::<SequenceState>();
        assert_eq!(state.next, 8);
        assert!(state.terminal);
        assert_eq!(state.in_flight.load(Ordering::Acquire), 8);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert_eq!(
            app.world()
                .resource::<SequenceState>()
                .in_flight
                .load(Ordering::Acquire),
            0
        );
        assert_eq!(
            app.world_mut()
                .query::<&Screenshot>()
                .iter(app.world())
                .count(),
            0
        );
        std::fs::remove_dir(directory).unwrap();
    }
}
