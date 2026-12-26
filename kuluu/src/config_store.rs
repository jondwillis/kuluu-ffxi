//! Config field values that no consuming plugin owns yet, kept per character
//! in `client-config.json` beside the other client settings, as the option
//! store keeps the option commands. Whether the reference keeps these fields
//! per character is unobserved.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use kuluu_render::hud::config_page::ConfigKey;
use kuluu_render::hud::config_page::ConfigKeyExt;
use serde::{Deserialize, Serialize};

pub const CONFIG_FILE_VERSION: u32 = 1;

/// The Map owns this setting. It shares the character's configuration file.
pub(crate) const MAP_ZOOM: ConfigKey = ConfigKey::new("map_zoom");

/// Config > Misc. 2 Background Aspect Ratio. The title Config writes it too, before any
/// character is chosen.
pub(crate) const BACKGROUND_ASPECT_RATIO: ConfigKey = ConfigKey::new("background_aspect_ratio");

/// The fields that hold one value for every character, kept in [`ConfigFile::shared`].
pub(crate) const SHARED_KEYS: [ConfigKey; 1] = [BACKGROUND_ASPECT_RATIO];

/// Stored Config fields per character id, by [`ConfigKey::name`].
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ConfigFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, BTreeMap<String, u16>>,
    /// The [`SHARED_KEYS`] values, by [`ConfigKey::name`].
    #[serde(default)]
    pub shared: BTreeMap<String, u16>,
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("client-config.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<ConfigFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ConfigFile {
                    version: CONFIG_FILE_VERSION,
                    chars: HashMap::new(),
                    shared: BTreeMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: ConfigFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > CONFIG_FILE_VERSION {
            return Err(anyhow!(
                "{} has Config schema version {}, this build understands up to {CONFIG_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// The values every character shares.
    pub fn load_shared(&self) -> Result<BTreeMap<ConfigKey, u16>> {
        Ok(shared_values(&self.load_all()?))
    }

    /// Replaces one shared value and rewrites the file atomically.
    pub fn save_shared(&self, key: ConfigKey, value: u16) -> Result<()> {
        let mut all = self.load_all()?;
        all.shared.insert(key.name().to_owned(), value);
        self.write(all)
    }

    /// One character's values, under the shared ones. Unknown keys and values
    /// the field cannot hold are dropped.
    pub fn load_for(&self, char_id: u32) -> Result<BTreeMap<ConfigKey, u16>> {
        let mut all = self.load_all()?;
        let shared = shared_values(&all);
        let saved = all.chars.remove(&char_id).unwrap_or_default();
        let mut values: BTreeMap<ConfigKey, u16> = saved
            .into_iter()
            .filter_map(|(name, value)| {
                if name == MAP_ZOOM.name() {
                    let zoom = kuluu_render::hud::map_screen::MapZoom::from_thousandths(value);
                    return Some((MAP_ZOOM, zoom.thousandths()));
                }
                let key = ConfigKey::from_name(&name)?;
                Some((key, key.admit(value)?))
            })
            .collect();
        values.extend(shared);
        Ok(values)
    }

    /// Replaces one character's values and rewrites the file atomically. An
    /// unreadable file is left alone, so it never costs another character
    /// their values.
    pub fn save_for(&self, char_id: u32, values: &BTreeMap<ConfigKey, u16>) -> Result<()> {
        let mut all = self.load_all()?;
        for key in SHARED_KEYS {
            if let Some(&value) = values.get(&key) {
                all.shared.insert(key.name().to_owned(), value);
            }
        }
        all.chars.insert(
            char_id,
            values
                .iter()
                .filter(|(key, _)| !SHARED_KEYS.contains(key))
                .map(|(key, value)| (key.name().to_owned(), *value))
                .collect(),
        );
        self.write(all)
    }

    fn write(&self, mut all: ConfigFile) -> Result<()> {
        all.version = CONFIG_FILE_VERSION;
        let bytes = serde_json::to_vec_pretty(&all).context("serialize Config values")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

fn shared_values(file: &ConfigFile) -> BTreeMap<ConfigKey, u16> {
    SHARED_KEYS
        .into_iter()
        .filter_map(|key| Some((key, key.admit(*file.shared.get(key.name())?)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value set before any character is chosen reaches every character, and a character's
    /// own change replaces it for all.
    #[test]
    fn the_aspect_level_is_one_value_for_every_character() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().join("client-config.json"));
        store.save_shared(BACKGROUND_ASPECT_RATIO, 0).unwrap();
        let loaded = store.load_for(7).unwrap();
        assert_eq!(loaded.get(&BACKGROUND_ASPECT_RATIO), Some(&0));
        store
            .save_for(7, &BTreeMap::from([(BACKGROUND_ASPECT_RATIO, 5)]))
            .unwrap();
        assert!(store.load_all().unwrap().chars[&7].is_empty());
        let other = store.load_for(8).unwrap();
        assert_eq!(other.get(&BACKGROUND_ASPECT_RATIO), Some(&5));
        assert_eq!(
            store.load_shared().unwrap().get(&BACKGROUND_ASPECT_RATIO),
            Some(&5)
        );
    }
}
