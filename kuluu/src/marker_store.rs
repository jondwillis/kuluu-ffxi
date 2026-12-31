use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{anyhow, Context, Result};
use bevy::app::{App, AppExit, Last, Plugin, Update};
use bevy::prelude::{
    resource_exists, DetectChanges, IntoScheduleConfigs, MessageReader, Res, ResMut, Resource,
};
use bevy::tasks::{IoTaskPool, TaskPool};
use kuluu_render::hud::map_screen::{MapMarker, MapMarkers};
use kuluu_render::snapshot::SceneState;
use serde::{Deserialize, Serialize};

pub const MARKER_FILE_VERSION: u32 = 1;

/// Pre-versioning files carry no `version`; they are read as 0 and upgraded on
/// the next write.
const MARKER_FILE_VERSION_LEGACY: u32 = 0;

type MarkersByZone = HashMap<u16, Vec<MapMarker>>;
type MarkersByChar = HashMap<u32, MarkersByZone>;

/// On-disk map markers, keyed by character id then zone id. Loaded into the
/// `MapMarkers` resource when a character logs in; saved whenever the player
/// places or removes a marker. Persistence is per character + zone (retail).
///
/// `deny_unknown_fields` makes an unrecognized shape a hard parse error instead
/// of an empty file that the next save would persist over.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MarkerFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub chars: MarkersByChar,
    /// Event landmarks per character, kept apart from the user's slots.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub landmarks: MarkersByChar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerLoad {
    Idle,
    Loaded(u32),
    Failed(u32),
}

impl MarkerLoad {
    fn char_id(self) -> Option<u32> {
        match self {
            MarkerLoad::Idle => None,
            MarkerLoad::Loaded(id) | MarkerLoad::Failed(id) => Some(id),
        }
    }

    /// Only a successful load may be written back; a `Failed` load leaves the
    /// on-disk file as the authority.
    fn saveable_char_id(self) -> Option<u32> {
        match self {
            MarkerLoad::Loaded(id) => Some(id),
            MarkerLoad::Idle | MarkerLoad::Failed(_) => None,
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct MarkerStoreRes {
    pub store: MarkerStore,
    /// The character id whose markers are currently in `MapMarkers`, so a login
    /// (or character switch) reloads exactly once.
    pub loaded: MarkerLoad,
    /// No config dir: the store points at a temp path the OS may wipe, so
    /// saves are refused rather than silently persisted somewhere volatile.
    pub read_only: bool,
    /// The user markers and landmarks of the loaded character as last loaded or
    /// queued for saving.
    persisted: (MarkersByZone, MarkersByZone),
    queue: Arc<SaveQueue>,
}

impl MarkerStoreRes {
    fn new(store: MarkerStore, read_only: bool) -> Self {
        Self {
            store,
            loaded: MarkerLoad::Idle,
            read_only,
            persisted: Default::default(),
            queue: Arc::default(),
        }
    }
}

#[derive(Debug)]
struct SaveJob {
    store: MarkerStore,
    char_id: u32,
    by_zone: MarkersByZone,
    landmarks: MarkersByZone,
}

/// Saves waiting for a thread that may block on the disk. One slot: a newer
/// save of the same character replaces one that has not started.
#[derive(Debug, Default)]
struct SaveQueue {
    pending: Mutex<Option<SaveJob>>,
    /// Held across each write, so writes keep their order and [`Self::drain`]
    /// returns only when nothing is in flight.
    writing: Mutex<()>,
    issue_notified: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SaveQueue {
    fn stage(&self, job: SaveJob) {
        *lock(&self.pending) = Some(job);
    }

    /// Writes what is pending on the calling thread.
    fn drain(&self) {
        let _writing = lock(&self.writing);
        let job = lock(&self.pending).take();
        let Some(job) = job else {
            return;
        };
        if let Err(e) = job
            .store
            .save_all_for(job.char_id, &job.by_zone, Some(&job.landmarks))
        {
            if self.first_issue() {
                tracing::warn!(path = %job.store.path().display(), error = %e, "markers: save failed");
            }
        }
    }

    fn first_issue(&self) -> bool {
        !self.issue_notified.swap(true, Ordering::Relaxed)
    }
}

#[derive(Debug, Clone)]
pub struct MarkerStore {
    path: PathBuf,
}

impl MarkerStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("markers.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<MarkerFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(MarkerFile {
                    version: MARKER_FILE_VERSION,
                    chars: MarkersByChar::new(),
                    landmarks: MarkersByChar::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file = match serde_json::from_slice::<MarkerFile>(&bytes) {
            Ok(file) => file,
            Err(versioned_err) => serde_json::from_slice::<MarkersByChar>(&bytes)
                .map(|chars| MarkerFile {
                    version: MARKER_FILE_VERSION_LEGACY,
                    chars,
                    landmarks: MarkersByChar::new(),
                })
                .map_err(|_| versioned_err)
                .with_context(|| format!("parse {}", self.path.display()))?,
        };
        if file.version > MARKER_FILE_VERSION {
            return Err(anyhow!(
                "{} has marker schema version {}, this build understands up to {MARKER_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// Markers for one character, empty if the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<HashMap<u16, Vec<MapMarker>>> {
        Ok(self.load_all()?.chars.remove(&char_id).unwrap_or_default())
    }

    /// Replace one character's section and rewrite the file atomically. Refuses
    /// to write when the existing file can't be read, so an unreadable file
    /// never costs another character their markers.
    pub fn save_for(&self, char_id: u32, by_zone: &HashMap<u16, Vec<MapMarker>>) -> Result<()> {
        self.save_all_for(char_id, by_zone, None)
    }

    /// Landmarks for one character, empty if absent.
    pub fn load_landmarks_for(&self, char_id: u32) -> Result<HashMap<u16, Vec<MapMarker>>> {
        Ok(self
            .load_all()?
            .landmarks
            .remove(&char_id)
            .unwrap_or_default())
    }

    /// Like [`Self::save_for`], and replaces the character's landmarks when given.
    pub fn save_all_for(
        &self,
        char_id: u32,
        by_zone: &HashMap<u16, Vec<MapMarker>>,
        landmarks: Option<&HashMap<u16, Vec<MapMarker>>>,
    ) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = MARKER_FILE_VERSION;
        all.chars.insert(char_id, by_zone.clone());
        if let Some(landmarks) = landmarks {
            if landmarks.is_empty() {
                all.landmarks.remove(&char_id);
            } else {
                all.landmarks.insert(char_id, landmarks.clone());
            }
        }
        let bytes = serde_json::to_vec_pretty(&all).context("serialize markers")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

pub fn load_or_default() -> MarkerStoreRes {
    match MarkerStore::default_path() {
        Ok(path) => MarkerStoreRes::new(MarkerStore::new(path), false),
        Err(e) => {
            tracing::warn!(error = %e, "markers: no config dir; markers will not persist");
            let path = std::env::temp_dir().join("ffxi-markers.json");
            MarkerStoreRes::new(MarkerStore::new(path), true)
        }
    }
}

/// Loads the marker file of the logged-in character, from `store` or from the client's own
/// path without one. [`MarkerPersistencePlugin`] writes the file back.
#[derive(Default)]
pub struct MarkerStorePlugin {
    pub store: Option<MarkerStore>,
}

impl Plugin for MarkerStorePlugin {
    fn build(&self, app: &mut App) {
        let res = match &self.store {
            Some(store) => MarkerStoreRes::new(store.clone(), false),
            None => load_or_default(),
        };
        app.insert_resource(res).add_systems(Update, load_markers);
    }
}

/// The one writer of the marker file for marker edits: saves them off the main thread and
/// finishes a pending save when the app exits. Without it the markers load read-only, and an
/// edit lasts until the next load.
pub struct MarkerPersistencePlugin;

impl Plugin for MarkerPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            persist_markers
                .after(load_markers)
                .run_if(resource_exists::<MarkerStoreRes>),
        )
        .add_systems(
            Last,
            flush_markers_on_exit
                .in_set(bevy::app::OnAppExitSystems)
                .run_if(resource_exists::<MarkerStoreRes>),
        );
    }
}

fn flush_markers_on_exit(mut exit: MessageReader<AppExit>, store: Res<MarkerStoreRes>) {
    if exit.read().next().is_some() {
        store.queue.drain();
    }
}

/// Load a character's saved markers on login or character switch. A failed load clears the
/// map display and parks in `MarkerLoad::Failed`, which never saves and never retries, so a
/// damaged file is left for the player to inspect rather than overwritten.
pub fn load_markers(
    scene_state: Res<SceneState>,
    mut markers: ResMut<MapMarkers>,
    mut store: ResMut<MarkerStoreRes>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if store.loaded.char_id() == Some(id) {
        return;
    }
    store.queue.drain();
    match store.store.load_for(id) {
        Ok(by_zone) => {
            markers.by_zone = by_zone;
            markers.landmarks = store.store.load_landmarks_for(id).unwrap_or_default();
            store.loaded = MarkerLoad::Loaded(id);
        }
        Err(e) => {
            tracing::warn!(path = %store.store.path().display(), error = %e, "markers: load failed");
            markers.by_zone = HashMap::new();
            markers.landmarks = HashMap::new();
            store.loaded = MarkerLoad::Failed(id);
        }
    }
    store.persisted = (markers.by_zone.clone(), markers.landmarks.clone());
}

/// Persist the in-memory `MapMarkers` when the player edits them. It runs after
/// [`load_markers`], so a fresh login never overwrites stored markers with an empty set. Any
/// state that blocks or fails saving is logged once per session through `tracing`; the
/// reference prints no chat line for it.
pub fn persist_markers(
    scene_state: Res<SceneState>,
    markers: Res<MapMarkers>,
    mut store: ResMut<MarkerStoreRes>,
) {
    if !markers.is_changed()
        || scene_state.snapshot.self_char_id.is_none()
        || (&markers.by_zone, &markers.landmarks) == (&store.persisted.0, &store.persisted.1)
    {
        return;
    }

    let blocked = if store.read_only {
        Some(format!(
            "not saved this session (no config dir; using {})",
            store.store.path().display()
        ))
    } else if matches!(store.loaded, MarkerLoad::Failed(_)) {
        Some(format!(
            "read-only this session ({} failed to load)",
            store.store.path().display()
        ))
    } else {
        None
    };

    match blocked {
        Some(reason) => {
            if store.queue.first_issue() {
                tracing::warn!("markers: {reason}");
            }
        }
        None => {
            if let Some(id) = store.loaded.saveable_char_id() {
                store.persisted = (markers.by_zone.clone(), markers.landmarks.clone());
                store.queue.stage(SaveJob {
                    store: store.store.clone(),
                    char_id: id,
                    by_zone: markers.by_zone.clone(),
                    landmarks: markers.landmarks.clone(),
                });
                let queue = store.queue.clone();
                IoTaskPool::get_or_init(TaskPool::default)
                    .spawn(async move { queue.drain() })
                    .detach();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;
    use kuluu_snapshot::{SceneSnapshot, Vec3};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "ffxi-markers-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ))
    }

    fn marker(x: f32, z: f32, label: &str) -> MapMarker {
        MapMarker::at(Vec3 { x, y: 0.0, z }, label)
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = MarkerStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/markers.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn load_missing_char_is_empty() {
        let store = MarkerStore::new(tmp_path());
        assert!(store.load_for(42).unwrap().is_empty());
    }

    #[test]
    fn save_and_load_roundtrips_per_char_and_zone() {
        let store = MarkerStore::new(tmp_path());
        let mut by_zone = HashMap::new();
        by_zone.insert(
            231u16,
            vec![marker(10.0, 20.0, "Home"), marker(-5.0, 3.0, "NM")],
        );
        store.save_for(7, &by_zone).unwrap();

        // A second character's markers coexist in the same file.
        let mut other = HashMap::new();
        other.insert(100u16, vec![marker(1.0, 1.0, "AH")]);
        store.save_for(9, &other).unwrap();

        let back = store.load_for(7).unwrap();
        assert_eq!(back.get(&231).map(|v| v.len()), Some(2));
        assert_eq!(store.load_for(9).unwrap().get(&100).unwrap()[0].label, "AH");
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn saved_file_carries_current_schema_version() {
        let store = MarkerStore::new(tmp_path());
        store.save_for(7, &HashMap::new()).unwrap();
        let file: MarkerFile =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(file.version, MARKER_FILE_VERSION);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn legacy_unversioned_file_still_loads_and_upgrades() {
        let store = MarkerStore::new(tmp_path());
        std::fs::write(store.path(), br#"{"7":{"231":[]}}"#).unwrap();
        assert!(store.load_for(7).unwrap().contains_key(&231));

        let mut by_zone = HashMap::new();
        by_zone.insert(100u16, vec![marker(1.0, 1.0, "AH")]);
        store.save_for(9, &by_zone).unwrap();

        assert!(store.load_for(7).unwrap().contains_key(&231));
        assert_eq!(store.load_for(9).unwrap().get(&100).unwrap()[0].label, "AH");
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn markers_saved_before_slots_load_placed_and_slotted_ones_round_trip() {
        let store = MarkerStore::new(tmp_path());
        std::fs::write(
            store.path(),
            br#"{"version":1,"chars":{"7":{"100":[{"world":{"x":1.0,"y":0.0,"z":2.0},"label":"Old"}]}}}"#,
        )
        .unwrap();
        let loaded = store.load_for(7).unwrap();
        let old = &loaded.get(&100).unwrap()[0];
        assert_eq!(
            (old.world, old.slot),
            (
                Some(Vec3 {
                    x: 1.0,
                    y: 0.0,
                    z: 2.0
                }),
                None
            )
        );

        let named = MapMarker {
            world: None,
            label: "Ab".into(),
            slot: Some(3),
        };
        let mut by_zone = HashMap::new();
        by_zone.insert(100u16, vec![named.clone()]);
        store.save_for(7, &by_zone).unwrap();
        assert_eq!(store.load_for(7).unwrap().get(&100).unwrap()[0], named);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn future_schema_version_is_a_load_error() {
        let store = MarkerStore::new(tmp_path());
        let future = MARKER_FILE_VERSION + 1;
        std::fs::write(
            store.path(),
            format!(r#"{{"version":{future},"chars":{{}}}}"#),
        )
        .unwrap();
        assert!(store.load_for(7).is_err());
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn corrupt_file_is_left_untouched_by_save() {
        let store = MarkerStore::new(tmp_path());
        let corrupt = br#"{"7": {"231": [ truncated"#;
        std::fs::write(store.path(), corrupt).unwrap();

        let mut by_zone = HashMap::new();
        by_zone.insert(231u16, vec![marker(0.0, 0.0, "New")]);
        assert!(store.save_for(7, &by_zone).is_err());

        assert_eq!(std::fs::read(store.path()).unwrap(), corrupt);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn save_does_not_drop_other_chars_when_load_fails() {
        let store = MarkerStore::new(tmp_path());
        let mut kept = HashMap::new();
        kept.insert(231u16, vec![marker(10.0, 20.0, "Home")]);
        store.save_for(7, &kept).unwrap();

        let mut file: MarkerFile =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        file.version = MARKER_FILE_VERSION + 1;
        std::fs::write(store.path(), serde_json::to_vec(&file).unwrap()).unwrap();
        let on_disk = std::fs::read(store.path()).unwrap();

        let mut other = HashMap::new();
        other.insert(100u16, vec![marker(1.0, 1.0, "AH")]);
        assert!(store.save_for(9, &other).is_err());

        assert_eq!(std::fs::read(store.path()).unwrap(), on_disk);
        let recovered: MarkerFile =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(
            recovered.chars.get(&7).unwrap().get(&231).unwrap()[0].label,
            "Home"
        );
        std::fs::remove_file(store.path()).ok();
    }

    fn sync_app(path: PathBuf, char_id: u32) -> App {
        let mut app = App::new();
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                self_char_id: Some(char_id),
                ..default()
            },
            ..default()
        });
        app.insert_resource(MapMarkers::default());
        app.insert_resource(MarkerStoreRes::new(MarkerStore::new(path), false));
        app.add_systems(Update, (load_markers, persist_markers).chain());
        app
    }

    /// Finishes the background save, so the file can be read.
    fn settle(app: &App) {
        app.world().resource::<MarkerStoreRes>().queue.drain();
    }

    fn issue_notified(app: &App) -> bool {
        let store = app.world().resource::<MarkerStoreRes>();
        store.queue.issue_notified.load(Ordering::Relaxed)
    }

    fn toasts(app: &App) -> Vec<String> {
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect()
    }

    #[test]
    fn failed_load_clears_stale_display_and_never_saves() {
        let path = tmp_path();
        let corrupt = br#"not json at all"#;
        std::fs::write(&path, corrupt).unwrap();

        let mut app = sync_app(path.clone(), 7);
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(231, vec![marker(1.0, 2.0, "StaleFromPrevChar")]);

        app.update();
        assert_eq!(
            app.world().resource::<MarkerStoreRes>().loaded,
            MarkerLoad::Failed(7)
        );
        assert!(
            app.world().resource::<MapMarkers>().by_zone.is_empty(),
            "failed load must not display another character's markers"
        );

        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(3.0, 4.0, "Later")]);
        app.update();

        assert_eq!(std::fs::read(&path).unwrap(), corrupt);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn failed_load_edit_pushes_no_chat_line() {
        let path = tmp_path();
        std::fs::write(&path, br#"not json at all"#).unwrap();

        let mut app = sync_app(path.clone(), 7);
        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(3.0, 4.0, "Later")]);
        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(101, vec![marker(5.0, 6.0, "Again")]);
        app.update();

        let toasts = toasts(&app);
        assert!(toasts.is_empty(), "{toasts:?}");
        assert!(issue_notified(&app));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn read_only_store_pushes_no_chat_line_and_never_writes() {
        let path = tmp_path();
        let mut app = sync_app(path.clone(), 7);
        app.world_mut().resource_mut::<MarkerStoreRes>().read_only = true;

        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(1.0, 1.0, "AH")]);
        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(101, vec![marker(2.0, 2.0, "Home")]);
        app.update();

        let toasts = toasts(&app);
        assert!(toasts.is_empty(), "{toasts:?}");
        assert!(issue_notified(&app));
        assert!(!path.exists(), "read-only store must not write");
    }

    #[test]
    fn save_into_missing_directory_succeeds() {
        let dir = tmp_path().with_extension("dir");
        let path = dir.join("nested").join("markers.json");
        let mut app = sync_app(path.clone(), 7);

        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(1.0, 1.0, "AH")]);
        app.update();
        settle(&app);

        assert!(path.exists());
        assert!(toasts(&app).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn failed_save_pushes_no_chat_line() {
        let dir = tmp_path().with_extension("dir");
        let path = dir.join("markers.json");
        std::fs::create_dir_all(path.join("blocker")).unwrap();
        let mut app = sync_app(path, 7);

        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(1.0, 1.0, "AH")]);
        app.update();
        settle(&app);

        assert!(toasts(&app).is_empty());
        assert!(issue_notified(&app));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn successful_save_emits_no_toast() {
        let path = tmp_path();
        let mut app = sync_app(path.clone(), 7);

        app.update();
        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(1.0, 1.0, "AH")]);
        app.update();
        settle(&app);

        assert!(toasts(&app).is_empty());
        assert!(path.exists());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn successful_load_permits_save() {
        let path = tmp_path();
        let store = MarkerStore::new(path.clone());
        let mut by_zone = HashMap::new();
        by_zone.insert(231u16, vec![marker(10.0, 20.0, "Home")]);
        store.save_for(7, &by_zone).unwrap();

        let mut app = sync_app(path.clone(), 7);
        app.update();
        assert_eq!(
            app.world().resource::<MarkerStoreRes>().loaded,
            MarkerLoad::Loaded(7)
        );

        app.world_mut()
            .resource_mut::<MapMarkers>()
            .by_zone
            .insert(100, vec![marker(1.0, 1.0, "AH")]);
        app.update();
        settle(&app);

        assert_eq!(store.load_for(7).unwrap().get(&100).unwrap()[0].label, "AH");
        std::fs::remove_file(&path).ok();
    }

    /// Removes the file, updates, and reports whether a save wrote it again.
    fn saved_by_next_update(app: &mut App, path: &Path) -> bool {
        std::fs::remove_file(path).ok();
        app.update();
        settle(app);
        path.exists()
    }

    #[test]
    fn a_marker_add_and_remove_each_save_once() {
        let path = tmp_path();
        let mut app = sync_app(path.clone(), 7);
        app.update();
        assert!(!saved_by_next_update(&mut app, &path), "load is not a save");

        let set = |app: &mut App, held: Option<MapMarker>| {
            app.world_mut()
                .resource_mut::<MapMarkers>()
                .set_slot(100, 0, held);
        };
        for held in [Some(marker(1.0, 1.0, "AH")), None] {
            set(&mut app, held);
            assert!(saved_by_next_update(&mut app, &path));
            assert!(!saved_by_next_update(&mut app, &path), "one save per edit");
        }
        app.world_mut().resource_mut::<MapMarkers>().set_changed();
        assert!(
            !saved_by_next_update(&mut app, &path),
            "same content is not saved"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn app_exit_flushes_a_pending_save() {
        let path = tmp_path();
        let mut app = App::new();
        app.add_message::<AppExit>();
        let store = MarkerStoreRes::new(MarkerStore::new(path.clone()), false);
        let mut by_zone = HashMap::new();
        by_zone.insert(231u16, vec![marker(10.0, 20.0, "Home")]);
        store.queue.stage(SaveJob {
            store: store.store.clone(),
            char_id: 7,
            by_zone,
            landmarks: HashMap::new(),
        });
        app.insert_resource(store);
        app.add_systems(Last, flush_markers_on_exit);

        app.update();
        assert!(!path.exists());
        app.world_mut().write_message(AppExit::Success);
        app.update();
        assert!(MarkerStore::new(path.clone())
            .load_for(7)
            .unwrap()
            .contains_key(&231));
        std::fs::remove_file(&path).ok();
    }
}
