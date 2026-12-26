//! Harness-only burst capture for effects trials: one `capture_burst` key-drive request
//! reads a frame back at a target rate and encodes the PNGs on the
//! burst's own threads. The client stamps each frame itself, so no host polling is needed.
//!
//! Bevy maps every screenshot readback on the async compute pool, so encoding there delays
//! the readbacks behind it, and asset loads with them. Frames that are requested but not yet
//! written are capped at [`MAX_IN_FLIGHT`]; past the cap, requests wait and the burst runs
//! longer instead of losing frames.
//!
//! A visible window is read directly. An occluded or locked one has no swapchain texture, so
//! the burst holds the screenshot request's offscreen route ([`OccludedCapture`]) and reads
//! the capture image; the window shows nothing until the burst ends.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::PrimaryWindow;

use super::{process_screenshot_requests, BurstRoute, OccludedCapture};
use crate::view_native::qos::{classify_current_thread, ThreadClass};

pub(crate) const MAX_FPS: f32 = 240.0;
pub(crate) const MAX_COUNT: u32 = 3600;
/// A burst with frames outstanding is abandoned when none is requested or written for this long.
/// It measures progress, so a long queue of frames still being written does not trip it.
const STALL_TIMEOUT: Duration = Duration::from_secs(10);
/// Frames requested but not yet written. Each holds a whole RGBA image (3.7 MB at 1280x720),
/// and 120 frames are 4 s of a 30 FPS grid.
const MAX_IN_FLIGHT: u32 = 120;
/// Upper and lower bounds on the PNG writer threads, taken from half the host's threads.
const WRITER_THREADS: (usize, usize) = (2, 4);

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
        if count > MAX_COUNT {
            tracing::error!(
                count,
                limit = MAX_COUNT,
                "capture burst over the frame limit"
            );
        }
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
    /// Read from the offscreen capture image rather than the window.
    offscreen: bool,
}

struct Sink {
    dir: PathBuf,
    fps: f32,
    count: u32,
    started: Instant,
    started_unix_s: f64,
    frames: Mutex<Vec<FrameStamp>>,
    finished_frames: AtomicU32,
    /// Client frames on which a due request waited for the in-flight cap.
    held_frames: AtomicU32,
    abandoned: OnceLock<String>,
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
            held_frames: AtomicU32::new(0),
            abandoned: OnceLock::new(),
            written: AtomicBool::new(false),
        }
    }

    /// Record one frame, written or failed, and close the burst after the last one.
    fn frame_done(&self, stamp: FrameStamp) {
        if let Ok(mut frames) = self.frames.lock() {
            frames.push(stamp);
        }
        let done = self.finished_frames.fetch_add(1, Ordering::AcqRel) + 1;
        if done >= self.count {
            self.finish();
        }
    }

    fn closed(&self) -> bool {
        self.written.load(Ordering::Acquire)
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
        "abandoned": sink.abandoned.get(),
        "started_unix_s": sink.started_unix_s,
        "clock": "request_s, readback_s, written_s are seconds since the burst began on the client monotonic clock; client_elapsed_s is Bevy Time<Real>",
        "summary": {
            "written": written.len(),
            "held_frames": sink.held_frames.load(Ordering::Acquire),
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
    /// Hands read-back images to the writer threads, which exit when every sender is dropped.
    encode: Sender<Job>,
    requested: u32,
    step: f64,
    finished_seen: u32,
    last_progress: Instant,
}

type Job = (FrameStamp, Image);

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Request,
    /// A request is due, but [`MAX_IN_FLIGHT`] frames are still outstanding.
    Hold,
    Wait,
    Done,
    Abandon,
}

/// `due` says the next grid point has passed and the window exists; `idle` is the time since
/// a frame was last requested or written.
fn next_step(requested: u32, finished: u32, count: u32, due: bool, idle: Duration) -> Step {
    if finished >= count {
        return Step::Done;
    }
    let outstanding = requested.saturating_sub(finished);
    if outstanding > 0 && idle >= STALL_TIMEOUT {
        return Step::Abandon;
    }
    if requested >= count || !due {
        Step::Wait
    } else if outstanding >= MAX_IN_FLIGHT {
        Step::Hold
    } else {
        Step::Request
    }
}

fn spawn_writers(sink: &Arc<Sink>) -> Sender<Job> {
    let (encode, jobs) = mpsc::channel::<Job>();
    let jobs = Arc::new(Mutex::new(jobs));
    let (low, high) = WRITER_THREADS;
    let threads = std::thread::available_parallelism()
        .map_or(low, |n| n.get() / 2)
        .clamp(low, high);
    for _ in 0..threads {
        let (sink, jobs) = (sink.clone(), jobs.clone());
        let spawned = std::thread::Builder::new()
            .name("capture burst writer".into())
            .spawn(move || write_frames(&sink, &jobs));
        if let Err(error) = spawned {
            tracing::error!(%error, "capture burst writer failed to start");
        }
    }
    encode
}

fn next_job(jobs: &Mutex<Receiver<Job>>) -> Option<Job> {
    jobs.lock().ok()?.recv().ok()
}

fn write_frames(sink: &Sink, jobs: &Mutex<Receiver<Job>>) {
    classify_current_thread(ThreadClass::AsyncCompute);
    while let Some((mut stamp, image)) = next_job(jobs) {
        // A closed burst has its record on disk; a later file would not be listed in it.
        if sink.closed() {
            continue;
        }
        let path = sink.dir.join(&stamp.file);
        match write_png(&path, image) {
            Ok(()) => stamp.written_s = Some(sink.started.elapsed().as_secs_f64()),
            Err(error) => {
                tracing::error!(%error, path = %path.display(), "capture burst frame failed")
            }
        }
        sink.frame_done(stamp);
    }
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
        let sink = Arc::new(Sink::new(request));
        burst.active = Some(Active {
            encode: spawn_writers(&sink),
            last_progress: sink.started,
            finished_seen: 0,
            sink,
            requested: 0,
            step: 1.0 / f64::from(request.fps),
        });
    }
}

/// Asks the screenshot route to stay set up while a burst runs.
fn hold_capture_target(burst: Res<BurstCapture>, capture: Option<ResMut<OccludedCapture>>) {
    let Some(mut capture) = capture else {
        return;
    };
    let active = burst.active.is_some();
    if capture.capture_burst_hold != active {
        capture.capture_burst_hold = active;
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
    capture: Option<Res<OccludedCapture>>,
) {
    let Some(active) = burst.active.as_mut() else {
        return;
    };
    let sink = active.sink.clone();
    let elapsed = sink.started.elapsed().as_secs_f64();
    let finished = sink.finished_frames.load(Ordering::Acquire);
    if finished != active.finished_seen {
        active.finished_seen = finished;
        active.last_progress = Instant::now();
    }
    let route = capture.map_or(BurstRoute::Primary, |capture| capture.burst_route());
    let pending = matches!(route, BurstRoute::Pending);
    let due =
        !pending && !windows.is_empty() && elapsed >= f64::from(active.requested) * active.step;
    let idle = active.last_progress.elapsed();
    // With nothing outstanding `next_step` would wait for an offscreen target forever.
    let step = if pending && active.requested < sink.count && idle >= STALL_TIMEOUT {
        Step::Abandon
    } else {
        next_step(active.requested, finished, sink.count, due, idle)
    };
    match step {
        Step::Request => {
            let index = active.requested;
            active.requested += 1;
            active.last_progress = Instant::now();
            let stamp = FrameStamp {
                index,
                file: format!("f{index:06}.png"),
                frame: frame.0,
                client_elapsed_s: real.elapsed_secs_f64(),
                request_s: elapsed,
                readback_s: 0.0,
                written_s: None,
                offscreen: matches!(route, BurstRoute::Offscreen(_)),
            };
            let screenshot = match route {
                BurstRoute::Offscreen(target) => Screenshot(target),
                BurstRoute::Primary | BurstRoute::Pending => Screenshot::primary_window(),
            };
            commands.spawn(screenshot).observe(queue_for_writing(
                sink,
                active.encode.clone(),
                stamp,
            ));
        }
        Step::Hold => {
            if sink.held_frames.fetch_add(1, Ordering::AcqRel) == 0 {
                tracing::warn!(
                    limit = MAX_IN_FLIGHT,
                    "capture burst slowed: frames are written slower than requested"
                );
            }
        }
        Step::Wait => {}
        Step::Done => burst.active = None,
        Step::Abandon => {
            let reason = format!(
                "no frame requested or written for {} s with {} outstanding; {finished} of {} done",
                STALL_TIMEOUT.as_secs(),
                active.requested.saturating_sub(finished),
                sink.count,
            );
            tracing::error!(%reason, "capture burst abandoned");
            // Only this system sets the reason, and it drops the burst here.
            let _ = sink.abandoned.set(reason);
            sink.finish();
            burst.active = None;
        }
    }
}

fn queue_for_writing(
    sink: Arc<Sink>,
    encode: Sender<Job>,
    stamp: FrameStamp,
) -> impl FnMut(On<ScreenshotCaptured>) + Send + Sync + 'static {
    move |captured| {
        let mut stamp = stamp.clone();
        stamp.readback_s = sink.started.elapsed().as_secs_f64();
        if encode.send((stamp, captured.image.clone())).is_err() {
            tracing::error!("capture burst frame dropped: no writer thread is running");
        }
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
        .add_systems(
            Update,
            (
                start_burst,
                hold_capture_target.before(process_screenshot_requests),
                step_burst.after(process_screenshot_requests),
            )
                .chain(),
        )
        .add_systems(Last, finish_on_exit.in_set(bevy::app::OnAppExitSystems));
}

#[cfg(test)]
mod tests {
    use super::super::burst_tests::capture_app;
    use super::*;
    use bevy::camera::RenderTarget;
    use bevy::window::WindowRef;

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
            offscreen: false,
        };
        let doc = timestamps_document(&sink, &[stamp(0, 0.0), stamp(1, 0.03), stamp(2, 0.1)]);
        assert_eq!(doc["complete"], true);
        let summary = &doc["summary"];
        assert_eq!(summary["written"], 3);
        assert!((summary["achieved_fps"].as_f64().unwrap() - 20.0).abs() < 1e-9);
        assert!((summary["max_gap_s"].as_f64().unwrap() - 0.07).abs() < 1e-9);
    }

    /// Run `next_step` against a 30 FPS client and grid with writers slower than the grid.
    #[test]
    fn long_burst_completes_when_writers_lag() {
        const COUNT: u32 = MAX_COUNT;
        const FPS: u32 = 30;
        // One frame written per this many client frames: 5 FPS, so the queue left after the
        // last request takes longer than the stall timeout to drain.
        const WRITE_EVERY: u32 = 6;
        let tick_time = Duration::from_secs(1) / FPS;
        let (mut requested, mut finished, mut held, mut peak) = (0, 0, 0, 0);
        let mut idle = Duration::ZERO;
        let mut last_request_tick = 0;
        for tick in 0..COUNT * WRITE_EVERY * 2 {
            if tick % WRITE_EVERY == 0 && finished < requested {
                finished += 1;
                idle = Duration::ZERO;
            }
            match next_step(requested, finished, COUNT, requested <= tick, idle) {
                Step::Request => {
                    requested += 1;
                    last_request_tick = tick;
                    idle = Duration::ZERO;
                }
                Step::Hold => held += 1,
                Step::Wait => {}
                Step::Done => {
                    assert_eq!((requested, finished), (COUNT, COUNT));
                    assert_eq!(peak, MAX_IN_FLIGHT);
                    assert!(held > 0);
                    assert!(tick_time * (tick - last_request_tick) > STALL_TIMEOUT);
                    return;
                }
                Step::Abandon => panic!("abandoned at {requested} requested, {finished} done"),
            }
            peak = peak.max(requested - finished);
            idle += tick_time;
        }
        panic!("never finished: {requested} requested, {finished} done");
    }

    #[test]
    fn stalled_burst_is_abandoned() {
        let just_short = STALL_TIMEOUT - Duration::from_millis(1);
        assert_eq!(next_step(5, 3, 5, false, just_short), Step::Wait);
        assert_eq!(next_step(5, 3, 5, false, STALL_TIMEOUT), Step::Abandon);
        assert_eq!(
            next_step(MAX_IN_FLIGHT, 0, MAX_COUNT, true, STALL_TIMEOUT),
            Step::Abandon
        );
        // Nothing outstanding: a slow grid or a missing window is not a stall.
        assert_eq!(next_step(3, 3, 5, false, STALL_TIMEOUT), Step::Wait);
    }

    #[test]
    fn writer_threads_close_the_burst_with_every_frame_listed() {
        let dir = std::env::temp_dir().join(format!("kuluu-burst-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sink = Arc::new(Sink::new(&BurstRequest {
            dir: dir.clone(),
            fps: 30.0,
            count: 8,
        }));
        let encode = spawn_writers(&sink);
        for index in 0..8 {
            let stamp = FrameStamp {
                index,
                file: format!("f{index:06}.png"),
                frame: index,
                client_elapsed_s: 0.0,
                request_s: 0.0,
                readback_s: 0.0,
                written_s: None,
                offscreen: false,
            };
            encode.send((stamp, Image::default())).unwrap();
        }
        let deadline = Instant::now() + STALL_TIMEOUT;
        let path = dir.join("timestamps.json");
        let doc: serde_json::Value = loop {
            let read = std::fs::read(&path).ok();
            if let Some(doc) = read.and_then(|b| serde_json::from_slice(&b).ok()) {
                break doc;
            }
            assert!(Instant::now() < deadline, "no timestamps.json");
            std::thread::sleep(Duration::from_millis(10));
        };
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(doc["complete"], true);
        assert_eq!(doc["frames"].as_array().map(Vec::len), Some(8));
    }

    /// A capture app whose window is occluded or not, running a burst into `dir`.
    fn bursting_app(occluded: bool, dir: &Path) -> (App, Entity) {
        let (mut app, _, camera) = capture_app(false, false);
        {
            let mut capture = app.world_mut().resource_mut::<OccludedCapture>();
            capture.parked = occluded;
            capture.occluded = occluded;
        }
        configure(&mut app);
        app.world_mut().write_message(BurstRequest {
            dir: dir.to_owned(),
            fps: MAX_FPS,
            count: 3,
        });
        (app, camera)
    }

    fn shot_targets(app: &mut App) -> Vec<RenderTarget> {
        app.world_mut()
            .query::<&Screenshot>()
            .iter(app.world())
            .map(|shot| shot.0.clone())
            .collect()
    }

    #[test]
    fn an_occluded_burst_reads_the_capture_image_and_restores_after() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, camera) = bursting_app(true, dir.path());
        app.update();
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Image(_))
        ));
        assert!(
            shot_targets(&mut app).is_empty(),
            "no frame before the cameras have rendered to the image"
        );
        app.update();
        let shots = shot_targets(&mut app);
        assert!(!shots.is_empty());
        assert!(shots
            .iter()
            .all(|target| matches!(target, RenderTarget::Image(_))));
        app.world_mut().resource_mut::<BurstCapture>().active = None;
        app.update();
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Window(WindowRef::Primary))
        ));
    }

    #[test]
    fn a_visible_burst_reads_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, camera) = bursting_app(false, dir.path());
        app.update();
        let shots = shot_targets(&mut app);
        assert!(!shots.is_empty());
        assert!(shots
            .iter()
            .all(|target| matches!(target, RenderTarget::Window(WindowRef::Primary))));
        assert!(matches!(
            app.world().get::<RenderTarget>(camera),
            Some(RenderTarget::Window(WindowRef::Primary))
        ));
    }
}
