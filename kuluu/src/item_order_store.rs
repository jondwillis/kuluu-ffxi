use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Update};
use kuluu_render::hud::item_detail::SortOptions;
use kuluu_render::snapshot::{system_chat_line, SceneState};
use serde::{Deserialize, Serialize};

pub const ITEM_ORDER_FILE_VERSION: u32 = 1;

/// On-disk Items display orders (inventory slot indices), keyed by character
/// id. The reference keeps this order client-side and per character across
/// relogs (artifacts/zdd19-items-20261031, kuluu-next-zdd.19).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ItemOrderFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct ItemOrderStore {
    path: PathBuf,
}

impl ItemOrderStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("item-order.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<ItemOrderFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ItemOrderFile {
                    version: ITEM_ORDER_FILE_VERSION,
                    chars: HashMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: ItemOrderFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > ITEM_ORDER_FILE_VERSION {
            return Err(anyhow!(
                "{} has item order schema version {}, this build understands up to {ITEM_ORDER_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// One character's order, empty if the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<Vec<u8>> {
        Ok(self.load_all()?.chars.remove(&char_id).unwrap_or_default())
    }

    /// Replace one character's order and rewrite the file atomically. Refuses
    /// to write when the existing file can't be read, so an unreadable file
    /// never costs another character their order.
    pub fn save_for(&self, char_id: u32, order: &[u8]) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = ITEM_ORDER_FILE_VERSION;
        all.chars.insert(char_id, order.to_vec());
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create dir {}", parent.display()))?;
        }
        let bytes = serde_json::to_vec_pretty(&all).context("serialize item order")?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes).with_context(|| format!("write {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("rename {} → {}", tmp.display(), self.path.display()))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemOrderLoad {
    Idle,
    Loaded(u32),
    /// A failed load never saves, so a damaged file stays for inspection.
    Failed(u32),
}

#[derive(Resource, Debug, Clone)]
pub struct ItemOrderStoreRes {
    pub store: Option<ItemOrderStore>,
    pub loaded: ItemOrderLoad,
    /// The order last loaded or written, so only real edits are saved.
    saved: Vec<u8>,
    save_issue_notified: bool,
}

impl ItemOrderStoreRes {
    pub fn new(store: Option<ItemOrderStore>) -> Self {
        Self {
            store,
            loaded: ItemOrderLoad::Idle,
            saved: Vec::new(),
            save_issue_notified: false,
        }
    }
}

/// No config dir: the order stays session-only rather than persisting
/// somewhere volatile.
pub fn load_or_default() -> ItemOrderStoreRes {
    match ItemOrderStore::default_path() {
        Ok(path) => ItemOrderStoreRes::new(Some(ItemOrderStore::new(path))),
        Err(e) => {
            tracing::warn!(error = %e, "item order: no config dir; order will not persist");
            ItemOrderStoreRes::new(None)
        }
    }
}

/// Load the character's order into `SortOptions::order` on login or switch,
/// then save it whenever Auto or a Manual move changes it.
pub fn sync_item_order(
    mut scene_state: ResMut<SceneState>,
    mut sort: ResMut<SortOptions>,
    mut res: ResMut<ItemOrderStoreRes>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    let current = match res.loaded {
        ItemOrderLoad::Idle => None,
        ItemOrderLoad::Loaded(c) | ItemOrderLoad::Failed(c) => Some(c),
    };
    if current != Some(id) {
        let loaded = match &res.store {
            Some(store) => store.load_for(id).map_err(|e| (store.path().to_owned(), e)),
            None => Ok(Vec::new()),
        };
        match loaded {
            Ok(order) => {
                res.loaded = ItemOrderLoad::Loaded(id);
                res.saved = order.clone();
                sort.order = order;
            }
            Err((path, e)) => {
                tracing::warn!(path = %path.display(), error = %e, "item order: load failed");
                res.loaded = ItemOrderLoad::Failed(id);
                res.saved = Vec::new();
                sort.order = Vec::new();
            }
        }
        res.save_issue_notified = false;
        return;
    }
    if sort.order == res.saved || res.loaded != ItemOrderLoad::Loaded(id) {
        return;
    }
    res.saved = sort.order.clone();
    let Some(store) = res.store.clone() else {
        return;
    };
    match store.save_for(id, &sort.order) {
        Ok(()) => res.save_issue_notified = false,
        Err(e) => {
            tracing::warn!(path = %store.path().display(), error = %e, "item order: save failed");
            if !res.save_issue_notified {
                scene_state
                    .push_local_toast(system_chat_line(format!("Item order: save failed ({e:#})")));
                res.save_issue_notified = true;
            }
        }
    }
}

/// Persists the Items display order per character. Host-side storage for the
/// reference's client-side order; omit it to keep the order session-only.
pub struct ItemOrderStorePlugin;

impl Plugin for ItemOrderStorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(load_or_default())
            .add_systems(Update, sync_item_order.run_if(has_sort_options));
    }
}

fn has_sort_options(sort: Option<Res<SortOptions>>) -> bool {
    sort.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;
    use kuluu_snapshot::SceneSnapshot;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "kuluu-item-order-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ))
    }

    fn app(path: PathBuf, char_id: u32) -> App {
        let mut app = App::new();
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                self_char_id: Some(char_id),
                ..default()
            },
            ..default()
        });
        app.init_resource::<SortOptions>();
        app.insert_resource(ItemOrderStoreRes::new(Some(ItemOrderStore::new(path))));
        app.add_systems(Update, sync_item_order);
        app
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = ItemOrderStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/item-order.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn order_round_trips_per_character() {
        let store = ItemOrderStore::new(tmp_path());
        store.save_for(7, &[5, 3, 4]).unwrap();
        store.save_for(9, &[1]).unwrap();
        assert_eq!(store.load_for(7).unwrap(), [5, 3, 4]);
        assert_eq!(store.load_for(9).unwrap(), [1]);
        assert!(store.load_for(11).unwrap().is_empty());
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn login_loads_and_edits_save() {
        let path = tmp_path();
        ItemOrderStore::new(path.clone())
            .save_for(7, &[2, 1])
            .unwrap();
        let mut app = app(path.clone(), 7);
        app.update();
        assert_eq!(app.world().resource::<SortOptions>().order, [2, 1]);

        app.world_mut().resource_mut::<SortOptions>().order = vec![1, 2, 3];
        app.update();
        assert_eq!(
            ItemOrderStore::new(path.clone()).load_for(7).unwrap(),
            [1, 2, 3]
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn switching_character_replaces_the_order() {
        let path = tmp_path();
        let store = ItemOrderStore::new(path.clone());
        store.save_for(7, &[2, 1]).unwrap();
        let mut app = app(path.clone(), 7);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(9);
        app.update();
        assert!(app.world().resource::<SortOptions>().order.is_empty());
        app.update();
        assert_eq!(store.load_for(7).unwrap(), [2, 1], "a switch saves nothing");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn failed_load_never_overwrites_the_file() {
        let path = tmp_path();
        let corrupt = br#"not json"#;
        std::fs::write(&path, corrupt).unwrap();
        let mut app = app(path.clone(), 7);
        app.update();
        assert_eq!(
            app.world().resource::<ItemOrderStoreRes>().loaded,
            ItemOrderLoad::Failed(7)
        );
        app.world_mut().resource_mut::<SortOptions>().order = vec![1];
        app.update();
        assert_eq!(std::fs::read(&path).unwrap(), corrupt);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn future_schema_version_is_a_load_error() {
        let store = ItemOrderStore::new(tmp_path());
        let future = ITEM_ORDER_FILE_VERSION + 1;
        std::fs::write(
            store.path(),
            format!(r#"{{"version":{future},"chars":{{}}}}"#),
        )
        .unwrap();
        assert!(store.load_for(7).is_err());
        std::fs::remove_file(store.path()).ok();
    }
}
