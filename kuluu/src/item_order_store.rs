use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Update};
use kuluu_render::hud::item_detail::SortOptions;
use kuluu_render::snapshot::SceneState;
use serde::{Deserialize, Serialize};

use crate::deferred_write::DeferredWrite;

pub const ITEM_ORDER_FILE_VERSION: u32 = 1;
const ITEM_ORDER_FILE: &str = "item-order.json";
const STORAGE_ORDER_FILE: &str = "storage-order.json";

/// On-disk display orders keyed by character id: Items (inventory slot
/// indices) and Emote List (emote ids), one file each. The reference keeps both
/// orders client-side across relogs.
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
        kuluu_session::config_dir::config_file(ITEM_ORDER_FILE)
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
                "{} has order schema version {}, this build understands up to {ITEM_ORDER_FILE_VERSION}",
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
        let bytes = serde_json::to_vec_pretty(&all).context("serialize item order")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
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
    /// The character and order that the persistence member has still to write.
    pending: Option<(u32, Vec<u8>)>,
    /// Names the order in log lines.
    label: &'static str,
}

impl ItemOrderStoreRes {
    pub fn new(store: Option<ItemOrderStore>) -> Self {
        Self {
            store,
            loaded: ItemOrderLoad::Idle,
            saved: Vec::new(),
            save_issue_notified: false,
            pending: None,
            label: "item order",
        }
    }

    /// The default store in `file` under the config directory. Without one the
    /// order stays session-only rather than persisting somewhere volatile.
    pub fn in_config_dir(file: &str, label: &'static str) -> Self {
        let store = match kuluu_session::config_dir::config_file(file) {
            Ok(path) => Some(ItemOrderStore::new(path)),
            Err(e) => {
                tracing::warn!(error = %e, "{label}: no config dir; order will not persist");
                None
            }
        };
        Self {
            label,
            ..Self::new(store)
        }
    }

    /// Loads the order of character `id` on login or switch, and records `order` to be
    /// written when it changed since. Returns the order to show after a load.
    pub fn sync(&mut self, id: u32, order: &[u8]) -> Option<Vec<u8>> {
        let current = match self.loaded {
            ItemOrderLoad::Idle => None,
            ItemOrderLoad::Loaded(c) | ItemOrderLoad::Failed(c) => Some(c),
        };
        let label = self.label;
        if current != Some(id) {
            let loaded = match &self.store {
                Some(store) => store.load_for(id).map_err(|e| (store.path().to_owned(), e)),
                None => Ok(Vec::new()),
            };
            return Some(match loaded {
                Ok(loaded) => {
                    self.loaded = ItemOrderLoad::Loaded(id);
                    self.saved = loaded.clone();
                    loaded
                }
                Err((path, e)) => {
                    tracing::warn!(path = %path.display(), error = %e, "{label}: load failed");
                    self.loaded = ItemOrderLoad::Failed(id);
                    self.saved = Vec::new();
                    Vec::new()
                }
            });
        }
        if order == self.saved || self.loaded != ItemOrderLoad::Loaded(id) {
            return None;
        }
        self.saved = order.to_vec();
        self.pending = Some((id, order.to_vec()));
        None
    }
}

impl DeferredWrite for ItemOrderStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, order)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, &order) {
            if !self.save_issue_notified {
                let label = self.label;
                tracing::warn!(path = %store.path().display(), error = %e, "{label}: save failed");
                self.save_issue_notified = true;
            }
        }
    }
}

/// Keeps `SortOptions::order` in step with the store: loaded on login or
/// switch, recorded for writing whenever Auto or a Manual move changes it.
pub fn sync_item_order(
    scene_state: Res<SceneState>,
    mut sort: ResMut<SortOptions>,
    mut res: ResMut<ItemOrderStoreRes>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if let Some(order) = res.sync(id, &sort.order) {
        sort.order = order;
    }
}

/// Each storage container's display order, as slot indices. Auto and Manual
/// move in a storage window write it; like the Items order it is client-side.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct StorageOrders(pub BTreeMap<u8, Vec<u8>>);

impl StorageOrders {
    /// The file layout is the Items one, so each container is stored as its
    /// id, its length and its slots.
    fn flatten(&self) -> Vec<u8> {
        let mut flat = Vec::new();
        for (&container, slots) in &self.0 {
            let len = u8::try_from(slots.len()).unwrap_or(u8::MAX);
            flat.extend([container, len]);
            flat.extend(slots.iter().take(usize::from(len)));
        }
        flat
    }

    fn unflatten(flat: &[u8]) -> Self {
        let mut orders = BTreeMap::new();
        let mut rest = flat;
        while let [container, len, tail @ ..] = rest {
            let len = usize::from(*len).min(tail.len());
            orders.insert(*container, tail[..len].to_vec());
            rest = &tail[len..];
        }
        Self(orders)
    }
}

#[derive(Resource)]
pub(crate) struct StorageOrderStoreRes(ItemOrderStoreRes);

impl DeferredWrite for StorageOrderStoreRes {
    fn write_pending(&mut self) {
        self.0.write_pending();
    }
}

/// Keeps [`StorageOrders`] in step with its store, as [`sync_item_order`] does
/// for the Items order.
pub(crate) fn sync_storage_order(
    scene_state: Res<SceneState>,
    mut orders: ResMut<StorageOrders>,
    res: Option<ResMut<StorageOrderStoreRes>>,
) {
    let (Some(id), Some(mut res)) = (scene_state.snapshot.self_char_id, res) else {
        return;
    };
    if let Some(flat) = res.0.sync(id, &orders.flatten()) {
        *orders = StorageOrders::unflatten(&flat);
    }
}

/// Loads the Items and storage display orders per character from the host-side
/// storage for the reference's client-side orders. Omit its persistence members
/// to keep edits session-only.
pub struct ItemOrderStorePlugin;

impl Plugin for ItemOrderStorePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ItemOrderStoreRes::in_config_dir(
            ITEM_ORDER_FILE,
            "item order",
        ))
        .init_resource::<StorageOrders>()
        .insert_resource(StorageOrderStoreRes(ItemOrderStoreRes::in_config_dir(
            STORAGE_ORDER_FILE,
            "storage order",
        )))
        .add_systems(
            Update,
            (sync_item_order.run_if(has_sort_options), sync_storage_order),
        );
    }
}

fn has_sort_options(sort: Option<Res<SortOptions>>) -> bool {
    sort.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred_write::StorePersistencePlugin;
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
        let mut app = loading_app(path, char_id);
        app.add_plugins(StorePersistencePlugin::<ItemOrderStoreRes>::default());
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
    fn storage_orders_round_trip_per_container_across_a_reload() {
        let path = tmp_path();
        let storage_app = |path: PathBuf| {
            let mut app = app(tmp_path(), 7);
            app.init_resource::<StorageOrders>()
                .insert_resource(StorageOrderStoreRes(ItemOrderStoreRes::new(Some(
                    ItemOrderStore::new(path),
                ))))
                .add_systems(Update, sync_storage_order)
                .add_plugins(StorePersistencePlugin::<StorageOrderStoreRes>::default());
            app.update();
            app
        };
        let mut first = storage_app(path.clone());
        let orders = StorageOrders(BTreeMap::from([(1, vec![5, 3, 4]), (8, vec![2])]));
        *first.world_mut().resource_mut::<StorageOrders>() = orders.clone();
        first.update();
        let second = storage_app(path.clone());
        assert_eq!(*second.world().resource::<StorageOrders>(), orders);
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

    #[test]
    fn without_the_persistence_members_an_edit_writes_nothing() {
        let (items, storage) = (tmp_path(), tmp_path());
        let mut app = loading_app(items.clone(), 7);
        app.init_resource::<StorageOrders>()
            .insert_resource(StorageOrderStoreRes(ItemOrderStoreRes::new(Some(
                ItemOrderStore::new(storage.clone()),
            ))))
            .add_systems(Update, sync_storage_order);
        app.update();
        app.world_mut().resource_mut::<SortOptions>().order = vec![1, 2];
        app.world_mut()
            .resource_mut::<StorageOrders>()
            .0
            .insert(1, vec![2, 1]);
        app.update();
        assert!(!items.exists());
        assert!(!storage.exists());
    }
}
