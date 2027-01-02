//! Per-character third-person view zoom. The reference keeps the last third-person zoom for each
//! character and restores it at every camera reset (docs/reference-camera-focal-research-20261201.md,
//! docs/camera-focal-zone291-paired-implement-08ef-w6-20261218.json). Range 242..900, default 350.
//! First person never reads or writes it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Time, Update};
use kuluu_render::camera::{apply_view_fov_system, ViewFov};
use kuluu_render::snapshot::SceneState;
use serde::{Deserialize, Serialize};

use crate::deferred_write::DeferredWrite;

pub const VIEW_ZOOM_FILE_VERSION: u32 = 1;

/// Seconds a changed zoom must hold still before it is written. Zone entry writes at once.
pub const SAVE_DEBOUNCE_SECS: f32 = 1.0;

/// On-disk focal lengths keyed by character id.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ViewZoomFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, f32>,
}

/// Clamps a stored or live focal into the zoom band. A non-finite value falls back to the default.
pub fn clamp_focal(focal: f32) -> f32 {
    if focal.is_finite() {
        focal.clamp(ViewFov::MIN_FOCAL, ViewFov::MAX_FOCAL)
    } else {
        kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH
    }
}

#[derive(Debug, Clone)]
pub struct ViewZoomStore {
    path: PathBuf,
}

impl ViewZoomStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("view-zoom.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<ViewZoomFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ViewZoomFile {
                    version: VIEW_ZOOM_FILE_VERSION,
                    chars: HashMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: ViewZoomFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > VIEW_ZOOM_FILE_VERSION {
            return Err(anyhow!(
                "{} has view zoom schema version {}, this build understands up to {VIEW_ZOOM_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// One character's saved focal, `None` if the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<Option<f32>> {
        Ok(self.load_all()?.chars.remove(&char_id).map(clamp_focal))
    }

    /// Replaces one character's focal and rewrites the file atomically. Refuses to write when the
    /// existing file cannot be read, so it never costs another character their zoom.
    pub fn save_for(&self, char_id: u32, focal: f32) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = VIEW_ZOOM_FILE_VERSION;
        all.chars.insert(char_id, clamp_focal(focal));
        let bytes = serde_json::to_vec_pretty(&all).context("serialize view zoom")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewZoomLoad {
    Idle,
    Loaded(u32),
    /// A failed load never saves, so a damaged file stays for inspection.
    Failed(u32),
}

#[derive(Resource, Debug, Clone)]
pub struct ViewZoomStoreRes {
    pub store: Option<ViewZoomStore>,
    pub loaded: ViewZoomLoad,
    /// The focal last loaded or written, so only real changes are saved.
    saved: f32,
    zone_generation: u64,
    quiet_secs: f32,
    last_seen: f32,
    save_issue_notified: bool,
    /// The character and focal that the persistence member has still to write.
    pending: Option<(u32, f32)>,
}

impl ViewZoomStoreRes {
    pub fn new(store: Option<ViewZoomStore>) -> Self {
        Self {
            store,
            loaded: ViewZoomLoad::Idle,
            saved: kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH,
            zone_generation: 0,
            quiet_secs: 0.0,
            last_seen: 0.0,
            save_issue_notified: false,
            pending: None,
        }
    }
}

impl DeferredWrite for ViewZoomStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, focal)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, focal) {
            if !self.save_issue_notified {
                tracing::warn!(path = %store.path().display(), error = %e, "view zoom: save failed");
                self.save_issue_notified = true;
            }
        }
    }
}

/// No config dir: the zoom stays session-only rather than persisting somewhere volatile.
pub fn load_or_default() -> ViewZoomStoreRes {
    match ViewZoomStore::default_path() {
        Ok(path) => ViewZoomStoreRes::new(Some(ViewZoomStore::new(path))),
        Err(e) => {
            tracing::warn!(error = %e, "view zoom: no config dir; zoom will not persist");
            ViewZoomStoreRes::new(None)
        }
    }
}

/// Seeds [`ViewFov`] from the character's saved focal at login or a character switch, and at every
/// zone entry (a camera reset). Records the live focal for writing after it holds still, and at
/// once on zone entry.
pub fn sync_view_zoom(
    scene_state: Res<SceneState>,
    time: Res<Time>,
    mut fov: ResMut<ViewFov>,
    mut res: ResMut<ViewZoomStoreRes>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    let current = match res.loaded {
        ViewZoomLoad::Idle => None,
        ViewZoomLoad::Loaded(c) | ViewZoomLoad::Failed(c) => Some(c),
    };
    let generation = scene_state.snapshot.zone_generation;
    let zone_entered = res.zone_generation != generation;
    res.zone_generation = generation;
    if current != Some(id) || (zone_entered && current == Some(id)) {
        if current != Some(id) {
            let loaded = match &res.store {
                Some(store) => store.load_for(id).map_err(|e| (store.path().to_owned(), e)),
                None => Ok(None),
            };
            let focal = match loaded {
                Ok(saved) => {
                    res.loaded = ViewZoomLoad::Loaded(id);
                    saved
                }
                Err((path, e)) => {
                    tracing::warn!(path = %path.display(), error = %e, "view zoom: load failed");
                    res.loaded = ViewZoomLoad::Failed(id);
                    None
                }
            };
            let focal =
                focal.unwrap_or(kuluu_render::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH);
            fov.focal_length = focal;
            res.saved = focal;
            res.last_seen = focal;
            res.quiet_secs = 0.0;
            return;
        }
        // Zone entry for the same character: flush, then restore the stored value.
        flush(&mut res, id, fov.focal_length);
        fov.focal_length = res.saved;
        res.last_seen = res.saved;
        res.quiet_secs = 0.0;
        return;
    }
    let live = clamp_focal(fov.focal_length);
    if live != res.last_seen {
        res.last_seen = live;
        res.quiet_secs = 0.0;
        return;
    }
    if live == res.saved || res.loaded != ViewZoomLoad::Loaded(id) {
        return;
    }
    res.quiet_secs += time.delta_secs();
    if res.quiet_secs >= SAVE_DEBOUNCE_SECS {
        flush(&mut res, id, live);
    }
}

fn flush(res: &mut ViewZoomStoreRes, id: u32, focal: f32) {
    let focal = clamp_focal(focal);
    if res.loaded != ViewZoomLoad::Loaded(id) || focal == res.saved {
        return;
    }
    res.saved = focal;
    res.pending = Some((id, focal));
}

/// Loads the third-person zoom per character from the host-side storage for the reference's
/// per-character config value. Omit its persistence member to keep zoom changes session-only.
pub struct ViewZoomStorePlugin;

impl Plugin for ViewZoomStorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(load_or_default()).add_systems(
            Update,
            sync_view_zoom
                .after(apply_view_fov_system)
                .run_if(|fov: Option<Res<ViewFov>>| fov.is_some()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred_write::StorePersistencePlugin;
    use bevy::prelude::*;
    use kuluu_snapshot::SceneSnapshot;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "kuluu-view-zoom-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ))
    }

    fn app(path: PathBuf, char_id: u32) -> App {
        let mut app = loading_app(path, char_id);
        app.add_plugins(StorePersistencePlugin::<ViewZoomStoreRes>::default());
        app
    }

    fn loading_app(path: PathBuf, char_id: u32) -> App {
        let mut app = App::new();
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                self_char_id: Some(char_id),
                ..default()
            },
            ..default()
        });
        app.init_resource::<ViewFov>();
        app.init_resource::<Time>();
        app.insert_resource(ViewZoomStoreRes::new(Some(ViewZoomStore::new(path))));
        app.add_systems(Update, sync_view_zoom);
        app
    }

    fn tick(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn focal(app: &App) -> f32 {
        app.world().resource::<ViewFov>().focal_length
    }

    #[test]
    fn clamp_holds_the_zoom_band() {
        assert_eq!(clamp_focal(100.0), 242.0);
        assert_eq!(clamp_focal(2000.0), 900.0);
        assert_eq!(clamp_focal(566.25), 566.25);
        assert_eq!(clamp_focal(f32::NAN), 350.0);
    }

    #[test]
    fn new_character_starts_at_default() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.world_mut().resource_mut::<ViewFov>().focal_length = 500.0;
        tick(&mut app, 0.1);
        assert_eq!(focal(&app), 350.0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn login_restores_and_out_of_band_values_clamp() {
        let path = tmp_path();
        std::fs::write(&path, r#"{"version":1,"chars":{"7":410.0,"8":5000.0}}"#).unwrap();
        let mut a = app(path.clone(), 7);
        tick(&mut a, 0.1);
        assert_eq!(focal(&a), 410.0);
        let mut b = app(path.clone(), 8);
        tick(&mut b, 0.1);
        assert_eq!(focal(&b), 900.0);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn zoom_saves_after_it_holds_still() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        tick(&mut app, 0.1);
        app.world_mut().resource_mut::<ViewFov>().focal_length = 530.0;
        tick(&mut app, 0.1);
        tick(&mut app, 0.5);
        assert_eq!(ViewZoomStore::new(path.clone()).load_for(7).unwrap(), None);
        tick(&mut app, 0.6);
        assert_eq!(
            ViewZoomStore::new(path.clone()).load_for(7).unwrap(),
            Some(530.0)
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn zone_entry_flushes_and_restores_the_stored_zoom() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        tick(&mut app, 0.1);
        app.world_mut().resource_mut::<ViewFov>().focal_length = 530.0;
        tick(&mut app, 0.1);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        tick(&mut app, 0.1);
        assert_eq!(focal(&app), 530.0);
        assert_eq!(
            ViewZoomStore::new(path.clone()).load_for(7).unwrap(),
            Some(530.0)
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn characters_keep_separate_zooms() {
        let path = tmp_path();
        let store = ViewZoomStore::new(path.clone());
        store.save_for(7, 242.0).unwrap();
        store.save_for(9, 566.25).unwrap();
        assert_eq!(store.load_for(7).unwrap(), Some(242.0));
        assert_eq!(store.load_for(9).unwrap(), Some(566.25));
        assert_eq!(store.load_for(11).unwrap(), None);
        let mut app = app(path.clone(), 7);
        tick(&mut app, 0.1);
        assert_eq!(focal(&app), 242.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(9);
        tick(&mut app, 0.1);
        assert_eq!(focal(&app), 566.25);
        assert_eq!(
            store.load_for(7).unwrap(),
            Some(242.0),
            "a switch saves nothing"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn failed_load_never_overwrites_the_file() {
        let path = tmp_path();
        std::fs::write(&path, b"not json").unwrap();
        let mut app = app(path.clone(), 7);
        tick(&mut app, 0.1);
        app.world_mut().resource_mut::<ViewFov>().focal_length = 600.0;
        tick(&mut app, 0.1);
        tick(&mut app, 2.0);
        assert_eq!(std::fs::read(&path).unwrap(), b"not json");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn without_the_persistence_member_a_held_zoom_writes_nothing() {
        let path = tmp_path();
        let mut app = loading_app(path.clone(), 7);
        tick(&mut app, 0.1);
        app.world_mut().resource_mut::<ViewFov>().focal_length = 530.0;
        tick(&mut app, 0.1);
        tick(&mut app, SAVE_DEBOUNCE_SECS * 2.0);
        assert!(!path.exists());
        assert_eq!(focal(&app), 530.0);
    }
}
