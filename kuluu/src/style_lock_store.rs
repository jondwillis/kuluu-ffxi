use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Update};
use kuluu_render::SceneState;
use serde::{Deserialize, Serialize};

use crate::deferred_write::DeferredWrite;
use crate::view_native::style_lock::{StyleLockRecordHandle, StyleLockSet, StyleLockState};

pub const STYLE_LOCK_FILE_VERSION: u32 = 1;

/// On-disk style lock state, keyed by character id. The reference kept it in
/// the character's `cnf.dat` across relaunches and sent it at zone entry
/// (docs/slash-command-november-retrial-observations.json, `persistence`).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct StyleLockFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, bool>,
}

#[derive(Debug, Clone)]
pub struct StyleLockStore {
    path: PathBuf,
}

impl StyleLockStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("style-lock.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<StyleLockFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(StyleLockFile {
                    version: STYLE_LOCK_FILE_VERSION,
                    chars: HashMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: StyleLockFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > STYLE_LOCK_FILE_VERSION {
            return Err(anyhow!(
                "{} has style lock schema version {}, this build understands up to {STYLE_LOCK_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// One character's state, `None` if the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<Option<bool>> {
        Ok(self.load_all()?.chars.get(&char_id).copied())
    }

    /// Writes every saved state into `record`, so the first login's zone-in
    /// burst has it before the character is identified.
    pub fn seed(&self, record: &StyleLockRecordHandle) -> Result<()> {
        for (char_id, on) in self.load_all()?.chars {
            record.0.set(char_id, on);
        }
        Ok(())
    }

    /// Replaces one character's state and rewrites the file atomically.
    /// Refuses to write when the existing file cannot be read, so an
    /// unreadable file never costs another character its state.
    pub fn save_for(&self, char_id: u32, on: bool) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = STYLE_LOCK_FILE_VERSION;
        all.chars.insert(char_id, on);
        let bytes = serde_json::to_vec_pretty(&all).context("serialize style lock")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

#[derive(Resource, Debug, Clone)]
pub struct StyleLockStoreRes {
    pub store: Option<StyleLockStore>,
    /// The character whose state was loaded. A failed load never saves, so a
    /// damaged file stays for inspection.
    loaded: Option<(u32, bool)>,
    /// The state last loaded or written, so only real changes are saved.
    saved: Option<bool>,
    /// The character and state that the persistence member has still to write.
    pending: Option<(u32, bool)>,
}

impl StyleLockStoreRes {
    pub fn new(store: Option<StyleLockStore>) -> Self {
        Self {
            store,
            loaded: None,
            saved: None,
            pending: None,
        }
    }
}

impl DeferredWrite for StyleLockStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, on)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, on) {
            tracing::warn!(path = %store.path().display(), error = %e, "style lock: save failed");
        }
    }
}

/// No config dir: the state stays session-only rather than persisting
/// somewhere volatile.
pub fn load_or_default() -> StyleLockStoreRes {
    match StyleLockStore::default_path() {
        Ok(path) => StyleLockStoreRes::new(Some(StyleLockStore::new(path))),
        Err(e) => {
            tracing::warn!(error = %e, "style lock: no config dir; state will not persist");
            StyleLockStoreRes::new(None)
        }
    }
}

/// Restores the character's saved state when the session identifies it, then
/// records each change a request makes for writing.
pub fn sync_style_lock(
    scene: Option<Res<SceneState>>,
    mut state: ResMut<StyleLockState>,
    mut res: ResMut<StyleLockStoreRes>,
) {
    let Some(id) = scene.and_then(|scene| scene.snapshot.self_char_id) else {
        return;
    };
    if state.char_id() != Some(id) {
        return;
    }
    let Some(store) = res.store.clone() else {
        return;
    };
    if res.loaded.map(|(c, _)| c) != Some(id) {
        match store.load_for(id) {
            Ok(saved) => {
                state.restore(saved);
                res.loaded = Some((id, true));
                res.saved = saved;
            }
            Err(e) => {
                tracing::warn!(path = %store.path().display(), error = %e, "style lock: load failed");
                res.loaded = Some((id, false));
            }
        }
        return;
    }
    if res.loaded != Some((id, true)) || state.on() == res.saved {
        return;
    }
    res.saved = state.on();
    if let Some(on) = state.on() {
        res.pending = Some((id, on));
    }
}

/// Loads the style lock state per character from the host-side storage for the
/// state the reference kept, and seeds the zone entry record with it. Omit its
/// persistence member to keep changes session-only. Needs the action shorthand plugin, which owns the state.
pub struct StyleLockStorePlugin;

impl Plugin for StyleLockStorePlugin {
    fn build(&self, app: &mut App) {
        let store = load_or_default();
        app.init_resource::<StyleLockRecordHandle>();
        if let Some(file) = &store.store {
            if let Err(e) = file.seed(app.world().resource::<StyleLockRecordHandle>()) {
                tracing::warn!(path = %file.path().display(), error = %e, "style lock: load failed");
            }
        }
        app.insert_resource(store).add_systems(
            Update,
            sync_style_lock
                .in_set(StyleLockSet::Restore)
                .run_if(bevy::ecs::schedule::common_conditions::resource_exists::<StyleLockState>),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred_write::StorePersistencePlugin;
    use kuluu_session::state::StyleLockMode;

    use crate::view_native::style_lock::add_style_lock_state;

    fn store_app(path: &Path, char_id: u32) -> App {
        let mut app = loading_app(path, char_id);
        app.add_plugins(StorePersistencePlugin::<StyleLockStoreRes>::default());
        app
    }

    fn loading_app(path: &Path, char_id: u32) -> App {
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(char_id);
        app.insert_resource(scene);
        add_style_lock_state(&mut app);
        app.insert_resource(StyleLockStoreRes::new(Some(StyleLockStore::new(path))));
        app.add_systems(Update, sync_style_lock.in_set(StyleLockSet::Restore));
        app
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = StyleLockStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/style-lock.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn a_saved_state_is_restored_and_recorded_for_the_next_login() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("style-lock.json");
        let mut app = store_app(&path, 13);
        app.update();
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.update();
        assert_eq!(StyleLockStore::new(&path).load_for(13).unwrap(), Some(true));
        assert_eq!(StyleLockStore::new(&path).load_for(14).unwrap(), None);

        let mut next = store_app(&path, 13);
        next.update();
        let state = *next.world().resource::<StyleLockState>();
        assert_eq!(state.resolve(StyleLockMode::On), StyleLockMode::OnSilent);
        let record = &next.world().resource::<StyleLockRecordHandle>().0;
        assert_eq!(record.zone_entry_mode(13), Some(StyleLockMode::OnSilent));
    }

    #[test]
    fn the_saved_states_are_recorded_before_any_character_is_known() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("style-lock.json");
        let store = StyleLockStore::new(&path);
        store.save_for(13, false).unwrap();
        store.save_for(14, true).unwrap();
        let record = StyleLockRecordHandle::default();
        store.seed(&record).unwrap();
        assert_eq!(record.0.zone_entry_mode(13), Some(StyleLockMode::Off));
        assert_eq!(record.0.zone_entry_mode(14), Some(StyleLockMode::OnSilent));
    }

    #[test]
    fn without_the_persistence_member_a_sent_request_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("style-lock.json");
        let mut app = loading_app(&path, 13);
        app.update();
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.update();
        assert!(!path.exists());
    }
}
