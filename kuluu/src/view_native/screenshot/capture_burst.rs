//! Harness-only burst capture for effects trials: one `capture_burst` key-drive request
//! reads the primary window back every frame at a target rate and encodes the PNGs off
//! the render thread. The client stamps each frame itself, so no host polling is needed.
//!
//! Only the primary-window route is used. An occluded window has no swapchain texture;
//! keep it visible, or use the per-request `screenshot` route.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::tasks::AsyncComputeTaskPool;
use bevy::window::PrimaryWindow;

pub(crate) const MAX_FPS: f32 = 240.0;
pub(crate) const MAX_COUNT: u32 = 3600;
/// A readback still missing this long after the last request is abandoned.
const READBACK_TIMEOUT: Duration = Duration::from_secs(10);

/// A validated `{"capture_burst":{"dir":d,"fps":N,"count":M}}` request.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct BurstRequest {
    pub(crate) dir: PathBuf,
    pub(crate) fps: f32,
    pub(crate) count: u32,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BurstFields {
    dir: PathBuf,
    fps: f32,
    count: u32,
}

impl BurstRequest {
    /// Decode the value of a `capture_burst` field. The directory must be absolute so the
    /// writer never depends on the client's working directory.
    pub(crate) fn parse(value: &serde_json::Value) -> Option<Self> {
        let BurstFields { dir, fps, count } = serde_json::from_value(value.clone()).ok()?;
        let dir_text = dir.to_str()?;
        let valid = !dir_text.is_empty()
            && !dir_text.contains('\0')
            && dir.is_absolute()
            && fps.is_finite()
            && fps > 0.0
            && (1..=MAX_COUNT).contains(&count);
        valid.then_some(Self {
            dir,
            fps: fps.min(MAX_FPS),
            count,
        })
    }
}

#[derive(Clone, Debug, serde::Serialize)]
struct FrameStamp {
    index: u32,
    file: String,
    /// Bevy `FrameCount` when the request was issued.
    frame: u32,
    /// The client's `Time<Real>` elapsed when the request was issued.
    client_elapsed_s: f64,
    /// Seconds since the burst began, on the client's monotonic clock, per stage.
    request_s: f64,
    readback_s: f64,
    written_s: Option<f64>,
}

struct Sink {
    dir: PathBuf,
    fps: f32,
    count: u32,
    started: Instant,
    started_unix_s: f64,
    frames: Mutex<Vec<FrameStamp>>,
    finished_frames: AtomicU32,
    written: AtomicBool,
}

impl Sink {
    fn new(request: &BurstRequest) -> Self {
        Self {
            dir: request.dir.clone(),
            fps: request.fps,
            count: request.count,
            started: Instant::now(),
            started_unix_s: unix_seconds(),
            frames: Mutex::new(Vec::new()),
            finished_frames: AtomicU32::new(0),
            written: AtomicBool::new(false),
        }
    }

    fn record(&self, stamp: FrameStamp) {
        if let Ok(mut frames) = self.frames.lock() {
            frames.push(stamp);
        }
    }

    /// Write `timestamps.json` once, whether the burst completed or was abandoned.
    fn finish(&self) {
        if self.written.swap(true, Ordering::AcqRel) {
            return;
        }
        let mut frames = self.frames.lock().map(|f| f.clone()).unwrap_or_default();
        frames.sort_by_key(|f| f.index);
        let doc = timestamps_document(self, &frames);
        let path = self.dir.join("timestamps.json");
        let write = serde_json::to_vec_pretty(&doc)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&path, bytes));
        if let Err(error) = write {
            tracing::error!(%error, path = %path.display(), "capture burst timestamps failed");
        }
    }
}

fn timestamps_document(sink: &Sink, frames: &[FrameStamp]) -> serde_json::Value {
    let written: Vec<&FrameStamp> = frames.iter().filter(|f| f.written_s.is_some()).collect();
    let gaps: Vec<f64> = written
        .windows(2)
        .map(|pair| pair[1].request_s - pair[0].request_s)
        .collect();
    let span = match (written.first(), written.last()) {
        (Some(a), Some(b)) => b.request_s - a.request_s,
        _ => 0.0,
    };
    serde_json::json!({
        "method": "client capture_burst",
        "target_fps": sink.fps,
        "requested_count": sink.count,
        "complete": written.len() == sink.count as usize,
        "started_unix_s": sink.started_unix_s,
        "clock": "request_s, readback_s, written_s are seconds since the burst began on the client monotonic clock; client_elapsed_s is Bevy Time<Real>",
        "summary": {
            "written": written.len(),
            "achieved_fps": if span > 0.0 { (written.len() - 1) as f64 / span } else { 0.0 },
            "max_gap_s": gaps.iter().cloned().fold(0.0, f64::max),
        },
        "frames": frames,
    })
}

/// The burst in progress, if any. One burst runs at a time.
#[derive(Resource, Default)]
pub(crate) struct BurstCapture {
    active: Option<Active>,
}

struct Active {
    sink: Arc<Sink>,
    requested: u32,
    step: f64,
    last_request: Instant,
}

fn unix_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

pub(crate) fn start_burst(
    mut requests: MessageReader<BurstRequest>,
    mut burst: ResMut<BurstCapture>,
) {
    for request in requests.read() {
        if burst.active.is_some() {
            tracing::warn!("capture burst ignored: one is already running");
            continue;
        }
        if let Err(error) = std::fs::create_dir_all(&request.dir) {
            tracing::error!(%error, dir = %request.dir.display(), "capture burst directory failed");
            continue;
        }
        let sink = Sink::new(request);
        burst.active = Some(Active {
            last_request: sink.started,
            sink: Arc::new(sink),
            requested: 0,
            step: 1.0 / f64::from(request.fps),
        });
    }
}

/// Issue at most one readback per frame, on a fixed grid from the burst start. A slow
/// frame is made up on following frames rather than shifting the grid.
pub(crate) fn step_burst(
    mut commands: Commands,
    mut burst: ResMut<BurstCapture>,
    frame: Res<FrameCount>,
    real: Res<Time<Real>>,
    windows: Query<(), With<PrimaryWindow>>,
) {
    let Some(active) = burst.active.as_mut() else {
        return;
    };
    let sink = active.sink.clone();
    let elapsed = sink.started.elapsed().as_secs_f64();
    if active.requested < sink.count {
        if windows.is_empty() || elapsed < f64::from(active.requested) * active.step {
            return;
        }
        let index = active.requested;
        active.requested += 1;
        active.last_request = Instant::now();
        let stamp = FrameStamp {
            index,
            file: format!("f{index:06}.png"),
            frame: frame.0,
            client_elapsed_s: real.elapsed_secs_f64(),
            request_s: elapsed,
            readback_s: 0.0,
            written_s: None,
        };
        commands
            .spawn(Screenshot::primary_window())
            .observe(encode_off_thread(sink, stamp));
        return;
    }
    let all_done = sink.finished_frames.load(Ordering::Acquire) >= sink.count;
    if all_done || active.last_request.elapsed() >= READBACK_TIMEOUT {
        if !all_done {
            tracing::warn!("capture burst abandoned: readbacks missing");
            sink.finish();
        }
        burst.active = None;
    }
}

fn encode_off_thread(
    sink: Arc<Sink>,
    stamp: FrameStamp,
) -> impl FnMut(On<ScreenshotCaptured>) + Send + Sync + 'static {
    move |captured| {
        let mut stamp = stamp.clone();
        stamp.readback_s = sink.started.elapsed().as_secs_f64();
        let image = captured.image.clone();
        let sink = sink.clone();
        // PNG encoding is CPU work; keep it off the render and simulation threads.
        AsyncComputeTaskPool::get()
            .spawn(async move {
                let path = sink.dir.join(&stamp.file);
                match write_png(&path, image) {
                    Ok(()) => stamp.written_s = Some(sink.started.elapsed().as_secs_f64()),
                    Err(error) => {
                        tracing::error!(%error, path = %path.display(), "capture burst frame failed")
                    }
                }
                sink.record(stamp);
                let done = sink.finished_frames.fetch_add(1, Ordering::AcqRel) + 1;
                if done >= sink.count {
                    sink.finish();
                }
            })
            .detach();
    }
}

fn write_png(path: &Path, image: Image) -> Result<(), String> {
    image
        .try_into_dynamic()
        .map_err(|e| e.to_string())?
        .save(path)
        .map_err(|e| e.to_string())
}

/// Write the partial record when the client exits mid-burst.
pub(crate) fn finish_on_exit(mut exits: MessageReader<AppExit>, burst: Res<BurstCapture>) {
    if exits.read().next().is_some() {
        if let Some(active) = burst.active.as_ref() {
            active.sink.finish();
        }
    }
}

pub(crate) fn configure(app: &mut App) {
    app.init_resource::<BurstCapture>()
        .add_message::<BurstRequest>()
        .add_systems(Update, (start_burst, step_burst).chain())
        .add_systems(Last, finish_on_exit);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Option<BurstRequest> {
        BurstRequest::parse(&serde_json::from_str(line).unwrap())
    }

    #[test]
    fn burst_request_parses_and_clamps() {
        let ok = parse(r#"{"dir":"/tmp/b","fps":30,"count":300}"#).expect("valid");
        assert_eq!((ok.fps, ok.count), (30.0, 300));
        let fast = parse(r#"{"dir":"/tmp/b","fps":1000,"count":1}"#).expect("clamped");
        assert_eq!(fast.fps, MAX_FPS);
        assert!(parse(&format!(
            r#"{{"dir":"/tmp/b","fps":30,"count":{MAX_COUNT}}}"#
        ))
        .is_some());
    }

    #[test]
    fn burst_request_rejects_unsafe_fields() {
        for bad in [
            r#"{"dir":"rel/b","fps":30,"count":3}"#,
            r#"{"dir":"","fps":30,"count":3}"#,
            r#"{"dir":"/tmp/b","fps":0,"count":3}"#,
            r#"{"dir":"/tmp/b","fps":-5,"count":3}"#,
            r#"{"dir":"/tmp/b","fps":30,"count":0}"#,
            r#"{"dir":"/tmp/b","fps":30,"count":3601}"#,
            r#"{"dir":"/tmp/b","fps":30}"#,
            r#"{"dir":"/tmp/b","fps":30,"count":3,"extra":1}"#,
            r#"{"dir":"/tmp/b","fps":"x","count":3}"#,
            r#"null"#,
        ] {
            assert!(parse(bad).is_none(), "{bad} must be rejected");
        }
    }

    #[test]
    fn timestamps_report_rate_and_largest_gap() {
        let request = BurstRequest {
            dir: PathBuf::from("/tmp/unused"),
            fps: 30.0,
            count: 3,
        };
        let sink = Sink::new(&request);
        let stamp = |index: u32, request_s: f64| FrameStamp {
            index,
            file: format!("f{index:06}.png"),
            frame: index,
            client_elapsed_s: request_s,
            request_s,
            readback_s: request_s + 0.01,
            written_s: Some(request_s + 0.05),
        };
        let doc = timestamps_document(&sink, &[stamp(0, 0.0), stamp(1, 0.03), stamp(2, 0.1)]);
        assert_eq!(doc["complete"], true);
        let summary = &doc["summary"];
        assert_eq!(summary["written"], 3);
        assert!((summary["achieved_fps"].as_f64().unwrap() - 20.0).abs() < 1e-9);
        assert!((summary["max_gap_s"].as_f64().unwrap() - 0.07).abs() < 1e-9);
    }
}
