//! The one reader of the current zone's DAT.
//!
//! [`ZoneDatPlugin`] reads the file of the effective zone in one task and keeps the last few
//! results by file id. A consumer asks [`ZoneDats::poll`] each frame until the file it wants is
//! there, so it never misses a result that lands frames after the zone changed. Work over the
//! whole file, or over many textures, goes into a [`ZoneDatJob`].
//!
//! Consumers run after [`ZoneDatSet`].

use std::collections::VecDeque;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, PoisonError, Weak};
use std::task::Poll;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::{block_on, poll_once, AsyncComputeTaskPool, Task};
use ffxi_dat::DatRoot;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};

#[cfg(not(target_arch = "wasm32"))]
use crate::action_assets::{parse_action_bytes, ActionAssets};
#[cfg(not(target_arch = "wasm32"))]
use crate::mesh_link::DatResourceTree;

/// Zone DATs kept, as many as [`crate::dat_mzb::ZONE_GEOM_CACHE_CAP`] keeps zone geometries.
pub const ZONE_DAT_CACHE_CAP: usize = 4;

/// Frames after a file lands in which its consumers may still start work: the landing frame, and
/// one more for a consumer that follows the weather sampled from the file.
const SETTLE_FRAMES: u8 = 2;

/// One zone DAT in memory, with its folder index.
pub struct ZoneDat {
    file_id: u32,
    #[cfg(not(target_arch = "wasm32"))]
    tree: DatResourceTree,
    #[cfg(target_arch = "wasm32")]
    bytes: Vec<u8>,
    #[cfg(not(target_arch = "wasm32"))]
    whole_assets: Mutex<Weak<ActionAssets>>,
}

impl ZoneDat {
    pub fn new(file_id: u32, bytes: Vec<u8>) -> Self {
        Self {
            file_id,
            #[cfg(not(target_arch = "wasm32"))]
            tree: DatResourceTree::new(bytes),
            #[cfg(target_arch = "wasm32")]
            bytes,
            #[cfg(not(target_arch = "wasm32"))]
            whole_assets: Mutex::default(),
        }
    }

    pub fn file_id(&self) -> u32 {
        self.file_id
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn bytes(&self) -> &[u8] {
        self.tree.bytes()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn tree(&self) -> &DatResourceTree {
        &self.tree
    }

    /// The effect assets of the whole file. This decodes every texture in the zone, so call it
    /// only from a [`ZoneDatJob`]. Jobs that overlap share one parse. The result is not retained,
    /// because the decoded textures of one zone are many times the size of its DAT.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn whole_assets(&self) -> Arc<ActionAssets> {
        let mut shared = self
            .whole_assets
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(assets) = shared.upgrade() {
            return assets;
        }
        let (_schedulers, assets, _cameras) = parse_action_bytes(self.bytes());
        let assets = Arc::new(assets);
        *shared = Arc::downgrade(&assets);
        assets
    }
}

/// The zone DATs read so far, by file id, and the read that is running.
#[derive(Resource, Default)]
pub struct ZoneDats {
    /// Newest first. `None` is a file that could not be read, which stays unreadable.
    entries: VecDeque<(u32, Option<Arc<ZoneDat>>)>,
    loading: Option<(u32, Task<Option<ZoneDat>>)>,
    current: Option<u32>,
    settling: u8,
    /// Cloned into every running [`ZoneDatJob`], so the count tells whether one runs.
    jobs: Arc<()>,
}

impl ZoneDats {
    /// The DAT of `file_id`. Pending until its read lands. Ready with `None` for no file and for
    /// a file that cannot be read.
    pub fn poll(&self, file_id: Option<u32>) -> Poll<Option<Arc<ZoneDat>>> {
        let Some(file_id) = file_id else {
            return Poll::Ready(None);
        };
        match self.entries.iter().find(|(id, _)| *id == file_id) {
            Some((_, dat)) => Poll::Ready(dat.clone()),
            None => Poll::Pending,
        }
    }

    /// Whether every consumer has what it takes from the DAT of `file_id`: the read landed, the
    /// consumers had their frames to react, and no [`ZoneDatJob`] runs.
    pub fn settled(&self, file_id: Option<u32>) -> bool {
        self.current == file_id
            && self.poll(file_id).is_ready()
            && self.settling == 0
            && Arc::strong_count(&self.jobs) == 1
    }

    /// Drops the running read and every kept file.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Puts `bytes` in place as the finished read of `file_id`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn insert(&mut self, file_id: u32, bytes: Option<Vec<u8>>) {
        let dat = bytes.map(|bytes| ZoneDat::new(file_id, bytes));
        self.publish(file_id, dat);
    }

    fn publish(&mut self, file_id: u32, dat: Option<ZoneDat>) {
        self.entries.retain(|(id, _)| *id != file_id);
        self.entries.push_front((file_id, dat.map(Arc::new)));
        self.entries.truncate(ZONE_DAT_CACHE_CAP);
        self.settling = SETTLE_FRAMES;
    }

    /// Advances one frame toward `want`. `reader` returns the read to run, or `None` while no
    /// install is known.
    fn drive<R>(&mut self, want: Option<u32>, reader: impl FnOnce(u32) -> Option<R>)
    where
        R: FnOnce() -> Option<Vec<u8>> + Send + 'static,
    {
        self.settling = self.settling.saturating_sub(1);
        if self.current != want {
            self.current = want;
            self.settling = SETTLE_FRAMES;
            let kept = self.entries.iter().position(|(id, _)| Some(*id) == want);
            if let Some(entry) = kept.and_then(|at| self.entries.remove(at)) {
                self.entries.push_front(entry);
            }
        }
        if self
            .loading
            .as_ref()
            .is_some_and(|(id, _)| Some(*id) != want)
        {
            self.loading = None;
        }
        let Some(file_id) = want else {
            return;
        };
        if self.poll(want).is_ready() {
            return;
        }
        if self.loading.is_none() {
            let Some(read) = reader(file_id) else {
                return;
            };
            let task = AsyncComputeTaskPool::get().spawn(async move { load(file_id, read) });
            self.loading = Some((file_id, task));
        }
        let landed = self
            .loading
            .as_mut()
            .and_then(|(_, task)| block_on(poll_once(task)));
        if let Some(dat) = landed {
            self.loading = None;
            self.publish(file_id, dat);
        }
    }
}

fn load(file_id: u32, read: impl FnOnce() -> Option<Vec<u8>>) -> Option<ZoneDat> {
    let start = Instant::now();
    let Some(bytes) = read() else {
        warn!(file_id, "zone DAT unreadable");
        return None;
    };
    let read_ms = millis_since(start);
    let size = bytes.len();
    let index_start = Instant::now();
    let dat = ZoneDat::new(file_id, bytes);
    debug!(
        file_id,
        size,
        read_ms,
        index_ms = millis_since(index_start),
        "zone DAT loaded off the main thread"
    );
    Some(dat)
}

fn read_zone_dat(root: &DatRoot, file_id: u32) -> Option<Vec<u8>> {
    let location = root.resolve(file_id).ok()?;
    std::fs::read(location.path_under(root)).ok()
}

fn millis_since(start: Instant) -> f32 {
    start.elapsed().as_secs_f32() * 1000.0
}

/// A consumer's work over a [`ZoneDat`] that is too long for a frame.
pub struct ZoneDatJob<K, T> {
    running: Option<(K, Task<T>, Arc<()>)>,
}

impl<K, T> Default for ZoneDatJob<K, T> {
    fn default() -> Self {
        Self { running: None }
    }
}

impl<K: PartialEq, T: Send + 'static> ZoneDatJob<K, T> {
    /// The result of `work` for `key`, once. Starts the work on the first call, and again when
    /// `key` differs from the running one, whose result is then dropped. The caller records the
    /// key it has, and stops calling.
    pub fn poll(
        &mut self,
        dats: &ZoneDats,
        consumer: &'static str,
        key: K,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        if self.running.as_ref().is_none_or(|(k, ..)| *k != key) {
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let start = Instant::now();
                let out = work();
                debug!(consumer, ms = millis_since(start), "zone DAT job finished");
                out
            });
            self.running = Some((key, task, Arc::clone(&dats.jobs)));
        }
        let (_, task, _) = self.running.as_mut()?;
        let out = block_on(poll_once(task))?;
        self.running = None;
        Some(out)
    }

    pub fn cancel(&mut self) {
        self.running = None;
    }
}

/// Logs how long a consumer held the main thread, when dropped.
pub struct MainThreadWork {
    consumer: &'static str,
    file_id: Option<u32>,
    start: Instant,
}

impl MainThreadWork {
    pub fn start(consumer: &'static str, file_id: Option<u32>) -> Self {
        Self {
            consumer,
            file_id,
            start: Instant::now(),
        }
    }
}

impl Drop for MainThreadWork {
    fn drop(&mut self) {
        debug!(
            consumer = self.consumer,
            file_id = ?self.file_id,
            ms = millis_since(self.start),
            "zone DAT consumer ran on the main thread"
        );
    }
}

/// The read of the current zone's DAT. Consumers order themselves after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZoneDatSet;

fn drive_zone_dats(
    scene_state: Option<Res<SceneState>>,
    dat_root: Option<Res<SharedDatRoot>>,
    mut dats: ResMut<ZoneDats>,
) {
    let want = scene_state.and_then(|scene| effective_zone_file_id(&scene.snapshot));
    dats.drive(want, |file_id| {
        let root = dat_root.and_then(|root| root.0.clone())?;
        Some(move || read_zone_dat(&root, file_id))
    });
}

/// Sole producer of [`ZoneDats`]. Every consumer plugin adds it through [`require_zone_dats`].
pub struct ZoneDatPlugin;

impl Plugin for ZoneDatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneDats>()
            .add_systems(Update, drive_zone_dats.in_set(ZoneDatSet));
    }
}

/// Adds [`ZoneDatPlugin`] unless another consumer has.
pub fn require_zone_dats(app: &mut App) {
    if !app.is_plugin_added::<ZoneDatPlugin>() {
        app.add_plugins(ZoneDatPlugin);
    }
}

/// Runs `app` until the consumers of the current zone's DAT have settled.
#[cfg(any(test, feature = "test-support"))]
pub fn update_until_settled(app: &mut App) {
    AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let deadline = Instant::now() + std::time::Duration::from_secs(60);
    loop {
        app.update();
        let want = effective_zone_file_id(&app.world().resource::<SceneState>().snapshot);
        if app.world().resource::<ZoneDats>().settled(want) {
            return;
        }
        assert!(Instant::now() < deadline, "the zone DAT did not settle");
        std::thread::yield_now();
    }
}

/// An app whose zone is a scene map with no install, so its DAT arrives only through
/// [`land_empty_dat`].
#[cfg(any(test, feature = "test-support"))]
pub fn app_awaiting_a_dat() -> App {
    AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let mut app = App::new();
    let mut scene = SceneState::default();
    scene.snapshot.event_scene_zone = Some(1);
    app.insert_resource(scene);
    require_zone_dats(&mut app);
    app
}

/// Lands a DAT without chunks for the zone of `app` and runs its consumers.
#[cfg(any(test, feature = "test-support"))]
pub fn land_empty_dat(app: &mut App) -> u32 {
    let file_id = effective_zone_file_id(&app.world().resource::<SceneState>().snapshot)
        .expect("the app has a zone");
    app.world_mut()
        .resource_mut::<ZoneDats>()
        .insert(file_id, Some(Vec::new()));
    update_until_settled(app);
    file_id
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::tasks::TaskPool;

    const ZONE: Option<u32> = Some(182);
    const EVENT_MAP: Option<u32> = Some(186);

    fn dats() -> ZoneDats {
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        ZoneDats::default()
    }

    fn no_read(_: u32) -> Option<fn() -> Option<Vec<u8>>> {
        panic!("the file is already here")
    }

    /// Drives until the read of `want` lands. The bytes are the file id.
    fn land(dats: &mut ZoneDats, want: Option<u32>) {
        while dats.poll(want).is_pending() {
            dats.drive(want, |id| Some(move || Some(id.to_le_bytes().to_vec())));
            std::thread::yield_now();
        }
    }

    fn bytes(dats: &ZoneDats, want: Option<u32>) -> Option<Vec<u8>> {
        match dats.poll(want) {
            Poll::Ready(Some(dat)) => Some(dat.bytes().to_vec()),
            _ => None,
        }
    }

    #[test]
    fn a_stale_read_never_publishes() {
        let mut dats = dats();
        // `drive` polls the read it starts, so a fast read could publish before it is stale.
        let stale = AsyncComputeTaskPool::get()
            .spawn(async { load(182, || Some(182u32.to_le_bytes().to_vec())) });
        dats.loading = Some((182, stale));
        land(&mut dats, EVENT_MAP);
        assert!(dats.poll(ZONE).is_pending());
        assert_eq!(bytes(&dats, EVENT_MAP), Some(186u32.to_le_bytes().to_vec()));
    }

    #[test]
    fn a_restore_reuses_the_kept_file() {
        let mut dats = dats();
        land(&mut dats, ZONE);
        land(&mut dats, EVENT_MAP);
        dats.drive(ZONE, no_read);
        assert_eq!(bytes(&dats, ZONE), Some(182u32.to_le_bytes().to_vec()));
        assert_eq!(dats.entries[0].0, 182, "the restored file is the newest");
    }

    #[test]
    fn an_unreadable_file_is_ready_and_empty_and_is_not_read_again() {
        let mut dats = dats();
        while dats.poll(ZONE).is_pending() {
            dats.drive(ZONE, |_| Some(|| None));
        }
        assert!(matches!(dats.poll(ZONE), Poll::Ready(None)));
        dats.drive(ZONE, no_read);
    }

    #[test]
    fn a_missing_install_keeps_the_file_pending() {
        let mut dats = dats();
        dats.drive(ZONE, |_| None::<fn() -> Option<Vec<u8>>>);
        assert!(dats.poll(ZONE).is_pending());
        assert!(!dats.settled(ZONE));
        land(&mut dats, ZONE);
        assert!(bytes(&dats, ZONE).is_some());
    }

    #[test]
    fn clear_drops_the_files_and_the_running_read() {
        let mut dats = dats();
        land(&mut dats, ZONE);
        dats.drive(EVENT_MAP, |_| Some(|| Some(Vec::new())));
        dats.clear();
        assert!(dats.loading.is_none());
        assert!(dats.poll(ZONE).is_pending());
        assert!(dats.poll(EVENT_MAP).is_pending());
    }

    #[test]
    fn a_running_job_holds_the_settled_state_and_yields_once() {
        let mut dats = dats();
        dats.insert(182, Some(Vec::new()));
        for _ in 0..=SETTLE_FRAMES {
            assert!(!dats.settled(ZONE));
            dats.drive(ZONE, no_read);
        }
        assert!(dats.settled(ZONE));

        let (release, gate) = std::sync::mpsc::channel::<()>();
        let mut job = ZoneDatJob::default();
        assert_eq!(
            job.poll(&dats, "test", 1, move || {
                let _ = gate.recv();
                7
            }),
            None
        );
        assert!(!dats.settled(ZONE));
        release.send(()).unwrap();
        let landed = loop {
            if let Some(out) = job.poll(&dats, "test", 1, || unreachable!("one start per key")) {
                break out;
            }
            std::thread::yield_now();
        };
        assert_eq!(landed, 7);
        assert!(dats.settled(ZONE));
    }

    #[test]
    fn a_new_key_drops_the_running_job() {
        let dats = dats();
        let mut job = ZoneDatJob::default();
        let _ = job.poll(&dats, "test", 1, || 1);
        let landed = loop {
            if let Some(out) = job.poll(&dats, "test", 2, || 2) {
                break out;
            }
            std::thread::yield_now();
        };
        assert_eq!(landed, 2);
    }
}
