//! Optional host receipts for the simulation frame consumed by a screenshot.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bevy::camera::RenderTarget;
use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot, ScreenshotCaptured};
use bevy::tasks::AsyncComputeTaskPool;
use sha2::{Digest, Sha256};

const MAX_PENDING: usize = 8;
const TIMEOUT: Duration = Duration::from_secs(10);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Resource, Default)]
pub(crate) struct CaptureProvenance {
    pending: Arc<AtomicUsize>,
}

pub(super) fn configure(app: &mut App) {
    if std::env::var("KULUU_SCREENSHOT_PROVENANCE").as_deref() == Ok("1") {
        app.init_resource::<CaptureProvenance>()
            .add_systems(Last, expire_captures);
    }
}

struct Permit(Arc<AtomicUsize>);

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl CaptureProvenance {
    fn admit(&self) -> Option<(u64, Permit)> {
        self.pending
            .try_update(Ordering::AcqRel, Ordering::Acquire, |pending| {
                (pending < MAX_PENDING).then_some(pending + 1)
            })
            .ok()?;
        let permit = Permit(self.pending.clone());
        let id = NEXT_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .ok()?;
        Some((id, permit))
    }
}

#[derive(Component)]
struct PendingCapture {
    id: u64,
    path: PathBuf,
    admitted: Instant,
    admission_unix_seconds: f64,
    source: Option<SourceFrame>,
    permit: Option<Permit>,
}

#[derive(Clone, Debug, serde::Serialize)]
struct SourceFrame {
    frame: u32,
    simulation_seconds: f64,
    real_seconds: f64,
    real_clock_update_unix_seconds: Option<f64>,
    extraction_unix_seconds: f64,
}

#[derive(serde::Serialize)]
struct CaptureReceipt {
    capture_id: u64,
    entity: String,
    source: SourceFrame,
    admission_unix_seconds: f64,
    readback_observed_unix_seconds: f64,
    image_publication_unix_seconds: f64,
    gpu_presentation_unix_seconds: Option<f64>,
    width: u32,
    height: u32,
    image_bytes: usize,
    image_sha256: String,
}

pub(super) fn spawn_capture(
    commands: &mut Commands,
    target: RenderTarget,
    path: PathBuf,
    provenance: Option<&CaptureProvenance>,
) {
    let Some(provenance) = provenance else {
        commands
            .spawn(Screenshot(target))
            .observe(save_to_disk(path));
        return;
    };
    let Some((id, permit)) = provenance.admit() else {
        tracing::warn!(path = %path.display(), "screenshot provenance admission limit reached");
        return;
    };
    commands
        .spawn((
            Screenshot(target),
            PendingCapture {
                id,
                path,
                admitted: Instant::now(),
                admission_unix_seconds: unix_seconds(),
                source: None,
                permit: Some(permit),
            },
        ))
        .observe(record_extraction)
        .observe(publish_capture);
}

// Bevy 0.20 applies Capturing in MainWorld during extract_screenshots, after rejecting duplicate targets.
// Observing that insertion binds the source clocks to the accepted entity without guessing schedule order.
fn record_extraction(
    event: On<Add<Capturing>>,
    frame: Option<Res<FrameCount>>,
    simulation: Option<Res<Time<Virtual>>>,
    real: Option<Res<Time<Real>>>,
    mut pending: Query<&mut PendingCapture>,
) {
    let Ok(mut pending) = pending.get_mut(event.entity) else {
        return;
    };
    let (Some(frame), Some(simulation), Some(real)) = (frame, simulation, real) else {
        return;
    };
    if pending.source.is_none() {
        let now = unix_seconds();
        pending.source = Some(SourceFrame {
            frame: frame.0,
            simulation_seconds: simulation.elapsed_secs_f64(),
            real_seconds: real.elapsed_secs_f64(),
            real_clock_update_unix_seconds: real
                .last_update()
                .map(|update| now - update.elapsed().as_secs_f64()),
            extraction_unix_seconds: now,
        });
    }
}

fn publish_capture(event: On<ScreenshotCaptured>, mut pending: Query<&mut PendingCapture>) {
    let Ok(mut pending) = pending.get_mut(event.entity) else {
        return;
    };
    let Some(permit) = pending.permit.take() else {
        return;
    };
    let Some(source) = pending.source.clone() else {
        tracing::error!(
            capture_id = pending.id,
            "screenshot lacks extraction provenance"
        );
        return;
    };
    let path = pending.path.clone();
    let image = event.image.clone();
    let receipt = CaptureReceipt {
        capture_id: pending.id,
        entity: format!("{:?}", event.entity),
        source,
        admission_unix_seconds: pending.admission_unix_seconds,
        readback_observed_unix_seconds: unix_seconds(),
        image_publication_unix_seconds: 0.0,
        gpu_presentation_unix_seconds: None,
        width: image.width(),
        height: image.height(),
        image_bytes: 0,
        image_sha256: String::new(),
    };
    // PNG encoding is CPU work; keep it off the background I/O pool and the measured simulation schedule.
    AsyncComputeTaskPool::get()
        .spawn(async move {
            let _permit = permit;
            if let Err(error) = publish_image(&path, image, receipt) {
                tracing::error!(%error, path = %path.display(), "screenshot publication failed");
            }
        })
        .detach();
}

fn expire_captures(pending: Query<(Entity, &PendingCapture)>, mut commands: Commands) {
    for (entity, capture) in &pending {
        if capture.permit.is_some() && capture.admitted.elapsed() >= TIMEOUT {
            tracing::warn!(capture_id = capture.id, "screenshot readback expired");
            commands.entity(entity).try_despawn();
        }
    }
}

fn unix_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("host clock precedes Unix epoch")
        .as_secs_f64()
}

fn receipt_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".capture.json");
    name.into()
}

fn publish_image(
    path: &Path,
    image: Image,
    mut receipt: CaptureReceipt,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use std::io::Write;
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
        != Some("png")
    {
        return Err("provenance captures support PNG output only".into());
    }
    if !matches!(
        image.texture_descriptor.format,
        TextureFormat::Rgba8Unorm
            | TextureFormat::Rgba8UnormSrgb
            | TextureFormat::Bgra8Unorm
            | TextureFormat::Bgra8UnormSrgb
    ) {
        return Err("provenance captures require an 8-bit RGBA or BGRA target".into());
    }
    let metadata = receipt_path(path);
    if path.exists() || metadata.exists() {
        return Err("provenance captures require unused output paths".into());
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("png");
    let partial = path.with_extension(format!(
        "capture-{}-{}.partial.{extension}",
        std::process::id(),
        receipt.capture_id
    ));
    let metadata_partial = receipt_path(&partial);
    // Reserve the temporary name before encoding. Final hard links reject pre-existing output names.
    let reservation = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&partial)?;
    drop(reservation);
    let mut metadata_owned = false;
    let result = (|| {
        // Match Bevy's SDR writer: alpha can contain brightness and must not survive PNG publication.
        image.try_into_dynamic()?.to_rgb8().save(&partial)?;
        let encoded = std::fs::read(&partial)?;
        receipt.image_bytes = encoded.len();
        receipt.image_sha256 = hex::encode(Sha256::digest(&encoded));
        std::fs::hard_link(&partial, path)?;
        let published = std::fs::read(path)?;
        if published != encoded {
            return Err("published screenshot differs from encoded image".into());
        }
        receipt.image_publication_unix_seconds = unix_seconds();
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&metadata_partial)?;
        metadata_owned = true;
        file.write_all(&serde_json::to_vec(&receipt)?)?;
        drop(file);
        std::fs::hard_link(&metadata_partial, &metadata)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(partial);
    if metadata_owned {
        let _ = std::fs::remove_file(metadata_partial);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::app::SubApp;
    use bevy::asset::{AssetPlugin, RenderAssetUsages};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::ScreenshotPlugin;
    use bevy::render::{ExtractSchedule, MainWorld, RenderApp};
    use bevy::window::{PrimaryWindow, WindowRef};

    fn extraction_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_resource::<CaptureProvenance>()
            .insert_resource(FrameCount(37));
        app.insert_sub_app(RenderApp, SubApp::new());
        app.add_plugins(ScreenshotPlugin);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app
    }

    fn request(app: &mut App, path: PathBuf) -> Entity {
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands, state: Res<CaptureProvenance>| {
                    spawn_capture(
                        &mut commands,
                        RenderTarget::Window(WindowRef::Primary),
                        path.clone(),
                        Some(&state),
                    );
                },
            )
            .unwrap();
        app.world_mut()
            .query::<(Entity, &PendingCapture)>()
            .iter(app.world())
            .max_by_key(|(_, pending)| pending.id)
            .unwrap()
            .0
    }

    fn extract(app: &mut App) {
        let mut render = app.remove_sub_app(RenderApp).unwrap();
        let mut main = MainWorld::default();
        std::mem::swap(&mut *main, app.world_mut());
        render.world_mut().insert_resource(main);
        render.world_mut().run_schedule(ExtractSchedule);
        let mut main = render.world_mut().remove_resource::<MainWorld>().unwrap();
        std::mem::swap(&mut *main, app.world_mut());
        app.insert_sub_app(RenderApp, render);
    }

    #[test]
    fn actual_bevy_extraction_stamps_only_the_accepted_duplicate_and_advances() {
        let mut app = extraction_app();
        let first = request(&mut app, "unused-first.png".into());
        let first_id = app.world().get::<PendingCapture>(first).unwrap().id;
        let second = request(&mut app, "unused-second.png".into());
        assert_ne!(
            first_id,
            app.world().get::<PendingCapture>(second).unwrap().id
        );
        extract(&mut app);
        let accepted: Vec<_> = app
            .world_mut()
            .query::<(Entity, &PendingCapture)>()
            .iter(app.world())
            .map(|(entity, capture)| (entity, capture.source.clone()))
            .collect();
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].1.as_ref().unwrap().frame, 37);
        assert!(app.world().get::<Capturing>(accepted[0].0).is_some());
        assert_eq!(
            app.world()
                .resource::<CaptureProvenance>()
                .pending
                .load(Ordering::Acquire),
            1
        );
        app.world_mut().resource_mut::<FrameCount>().0 = 38;
        let next = request(&mut app, "unused-next.png".into());
        extract(&mut app);
        assert_eq!(
            app.world()
                .get::<PendingCapture>(next)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .frame,
            38
        );
        assert_eq!(
            app.world()
                .get::<PendingCapture>(accepted[0].0)
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .frame,
            37
        );
    }

    #[test]
    fn actual_bevy_burst_extracts_consecutive_sources_without_retarget_gaps() {
        let (mut app, _, camera) = super::super::burst_tests::capture_app(true, true);
        app.insert_sub_app(RenderApp, SubApp::new());
        app.add_plugins(ScreenshotPlugin);
        app.world_mut()
            .write_message(super::super::ScreenshotRequest::automation(
                "unused-burst-initial.png".into(),
            ));
        app.update();
        extract(&mut app);
        let target = app
            .world()
            .get::<RenderTarget>(camera)
            .unwrap()
            .normalize(None);
        let first_frame = app.world().resource::<FrameCount>().0 + 1;
        for step in 0..4 {
            app.world_mut()
                .write_message(super::super::ScreenshotRequest::automation(
                    format!("unused-burst-{step}.png").into(),
                ));
            app.update();
            extract(&mut app);
            assert_eq!(
                app.world()
                    .get::<RenderTarget>(camera)
                    .unwrap()
                    .normalize(None),
                target
            );
            let mut frames: Vec<_> = app
                .world_mut()
                .query::<&PendingCapture>()
                .iter(app.world())
                .map(|pending| pending.source.as_ref().unwrap().frame)
                .collect();
            frames.sort_unstable();
            assert_eq!(
                frames,
                (first_frame..=first_frame + step).collect::<Vec<_>>()
            );
            assert_eq!(
                app.world()
                    .resource::<CaptureProvenance>()
                    .pending
                    .load(Ordering::Acquire),
                (step + 1) as usize
            );
            assert!(app
                .world()
                .resource::<Messages<kuluu_render::snapshot::ToastEvent>>()
                .is_empty());
        }
        assert!(app.world().get::<IsDefaultUiCamera>(camera).is_some());
    }

    #[test]
    fn pending_budget_is_bounded_and_despawn_releases_admission() {
        let mut app = extraction_app();
        for _ in 0..MAX_PENDING + 3 {
            request(&mut app, "unused.png".into());
        }
        assert_eq!(
            app.world_mut()
                .query::<&PendingCapture>()
                .iter(app.world())
                .count(),
            MAX_PENDING
        );
        let entities: Vec<_> = app
            .world_mut()
            .query_filtered::<Entity, With<PendingCapture>>()
            .iter(app.world())
            .collect();
        for entity in entities {
            app.world_mut().despawn(entity);
        }
        assert_eq!(
            app.world()
                .resource::<CaptureProvenance>()
                .pending
                .load(Ordering::Acquire),
            0
        );
        request(&mut app, "unused-again.png".into());
        assert_eq!(
            app.world()
                .resource::<CaptureProvenance>()
                .pending
                .load(Ordering::Acquire),
            1
        );
    }

    #[test]
    fn unresolved_target_has_no_source_and_expires_without_receipt() {
        let mut app = extraction_app();
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut().despawn(window);
        let entity = request(&mut app, "unused-invalid.png".into());
        extract(&mut app);
        let mut pending = app.world_mut().get_mut::<PendingCapture>(entity).unwrap();
        assert!(pending.source.is_none());
        pending.admitted = Instant::now() - TIMEOUT;
        app.world_mut().run_system_once(expire_captures).unwrap();
        assert!(app.world().get::<PendingCapture>(entity).is_none());
        assert_eq!(
            app.world()
                .resource::<CaptureProvenance>()
                .pending
                .load(Ordering::Acquire),
            0
        );
    }

    fn receipt() -> CaptureReceipt {
        CaptureReceipt {
            capture_id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            entity: "test".into(),
            source: SourceFrame {
                frame: 37,
                simulation_seconds: 1.0,
                real_seconds: 1.0,
                real_clock_update_unix_seconds: Some(100.0),
                extraction_unix_seconds: 100.01,
            },
            admission_unix_seconds: 99.0,
            readback_observed_unix_seconds: 100.02,
            image_publication_unix_seconds: 0.0,
            gpu_presentation_unix_seconds: None,
            width: 2,
            height: 1,
            image_bytes: 0,
            image_sha256: String::new(),
        }
    }

    fn image() -> Image {
        Image::new_fill(
            Extent3d {
                width: 2,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[30, 60, 90, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }

    fn decode_png(bytes: &[u8]) -> Vec<u8> {
        use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
        Image::from_buffer(
            bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::default(),
            RenderAssetUsages::default(),
        )
        .unwrap()
        .try_into_dynamic()
        .unwrap()
        .to_rgb8()
        .into_raw()
    }

    #[test]
    fn async_publication_releases_permit_after_success_or_failure_despite_entity_cleanup() {
        for existing_output in [false, true] {
            let mut app = extraction_app();
            let directory = std::env::temp_dir().join(format!(
                "kuluu-async-publication-{}-{}",
                std::process::id(),
                receipt().capture_id
            ));
            std::fs::create_dir(&directory).unwrap();
            let path = directory.join("frame.png");
            if existing_output {
                std::fs::write(&path, b"existing image").unwrap();
            }
            let entity = request(&mut app, path.clone());
            extract(&mut app);
            let capture = app.world().get::<PendingCapture>(entity).unwrap();
            let id = capture.id;
            // The receipt is read back from text, so the expected value takes the same text round trip.
            let source: serde_json::Value = serde_json::from_str(
                &serde_json::to_string(capture.source.as_ref().unwrap()).unwrap(),
            )
            .unwrap();
            let state = app.world().resource::<CaptureProvenance>();
            let pending = state.pending.clone();
            let held: Vec<_> = (1..MAX_PENDING).map(|_| state.admit().unwrap()).collect();
            assert!(state.admit().is_none());
            app.world_mut().trigger(ScreenshotCaptured {
                entity,
                image: image(),
            });
            assert!(app
                .world()
                .get::<PendingCapture>(entity)
                .unwrap()
                .permit
                .is_none());
            app.world_mut().trigger(ScreenshotCaptured {
                entity,
                image: image(),
            });
            app.world_mut().despawn(entity);
            let deadline = Instant::now() + Duration::from_secs(5);
            while pending.load(Ordering::Acquire) == MAX_PENDING {
                assert!(Instant::now() < deadline, "publication task did not finish");
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(pending.load(Ordering::Acquire), MAX_PENDING - 1);
            if existing_output {
                assert_eq!(std::fs::read(&path).unwrap(), b"existing image");
                assert!(!receipt_path(&path).exists());
                assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
            } else {
                let png = std::fs::read(&path).unwrap();
                let metadata: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(receipt_path(&path)).unwrap()).unwrap();
                assert_eq!(metadata["capture_id"], id);
                assert_eq!(metadata["entity"], format!("{entity:?}"));
                assert_eq!(metadata["source"], source);
                assert_eq!(metadata["width"], 2);
                assert_eq!(metadata["height"], 1);
                assert_eq!(metadata["image_bytes"], png.len());
                assert_eq!(metadata["image_sha256"], hex::encode(Sha256::digest(&png)));
                assert_eq!(decode_png(&png), [30, 60, 90, 30, 60, 90]);
                assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 2);
            }
            drop(app.world().resource::<CaptureProvenance>().admit().unwrap());
            assert_eq!(pending.load(Ordering::Acquire), MAX_PENDING - 1);
            drop(held);
            assert_eq!(pending.load(Ordering::Acquire), 0);
            std::fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn gated_sdr_png_matches_actual_bevy_writer_with_nonopaque_alpha() {
        let sample = receipt();
        let directory = std::env::temp_dir().join(format!(
            "kuluu-writer-{}-{}",
            std::process::id(),
            sample.capture_id
        ));
        std::fs::create_dir(&directory).unwrap();
        let ordinary = directory.join("ordinary.png");
        let gated = directory.join("gated.png");
        let mut pixels = image();
        pixels.data = Some(vec![30, 60, 90, 0, 90, 60, 30, 128]);
        let mut app = App::new();
        let entity = app
            .world_mut()
            .spawn_empty()
            .observe(save_to_disk(ordinary.clone()))
            .id();
        app.world_mut().flush();
        app.world_mut().trigger(ScreenshotCaptured {
            entity,
            image: pixels.clone(),
        });
        publish_image(&gated, pixels, sample).unwrap();
        let ordinary = std::fs::read(ordinary).unwrap();
        let gated = std::fs::read(gated).unwrap();
        for bytes in [&ordinary, &gated] {
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 2);
            assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 1);
            assert_eq!(
                &bytes[24..26],
                &[8, 2],
                "PNG must contain 8-bit RGB without alpha"
            );
        }
        assert_eq!(decode_png(&gated), decode_png(&ordinary));
        assert_eq!(decode_png(&gated), [30, 60, 90, 90, 60, 30]);
        let mut hdr = image();
        hdr.texture_descriptor.format = TextureFormat::Rgba16Float;
        hdr.data = Some(vec![0; 16]);
        let failed = directory.join("hdr.png");
        assert!(publish_image(&failed, hdr, receipt()).is_err());
        assert!(!failed.exists());
        assert!(!receipt_path(&failed).exists());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn publication_receipt_identifies_exact_image_and_never_overwrites() {
        let sample = receipt();
        let directory = std::env::temp_dir().join(format!(
            "kuluu-provenance-{}-{}",
            std::process::id(),
            sample.capture_id
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("frame.png");
        publish_image(&path, image(), sample).unwrap();
        let png = std::fs::read(&path).unwrap();
        let metadata: serde_json::Value =
            serde_json::from_slice(&std::fs::read(receipt_path(&path)).unwrap()).unwrap();
        assert_eq!(metadata["source"]["frame"], 37);
        assert_eq!(metadata["width"], 2);
        assert_eq!(metadata["height"], 1);
        assert_eq!(metadata["image_bytes"], png.len());
        assert_eq!(metadata["image_sha256"], hex::encode(Sha256::digest(&png)));
        assert!(metadata["gpu_presentation_unix_seconds"].is_null());
        assert!(publish_image(&path, image(), receipt()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), png);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 2);
        let failed = directory.join("bad.unsupported_format");
        assert!(publish_image(&failed, image(), receipt()).is_err());
        assert!(!failed.exists());
        assert!(!receipt_path(&failed).exists());
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 2);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
