//! Config field values that this file owns, kept per character in
//! `client-config.json` beside the other client settings, as the option store
//! keeps the option commands. The reference keeps the Config fields per
//! character (docs/config-persistence-scopes-paired-implement-d433-w211-20261227.json).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use kuluu_render::hud::config_page::ConfigKey;
use kuluu_render::hud::config_page::ConfigKeyExt;
use serde::{Deserialize, Serialize};

pub const CONFIG_FILE_VERSION: u32 = 1;

/// The Map owns this setting. It shares the character's configuration file.
pub(crate) const MAP_ZOOM: ConfigKey = ConfigKey::new("map_zoom");

/// The Search area list owns this setting: 1 lists the zones, 0 the regions.
pub(crate) const SEARCH_AREA_ZONES: ConfigKey = ConfigKey::new("search_area_zones");

/// Stored Config fields per character id, by [`ConfigKey::name`].
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct ConfigFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, BTreeMap<String, u16>>,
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

    /// One character's values, empty when nothing is stored for the character.
    pub fn load_for(&self, char_id: u32) -> Result<BTreeMap<ConfigKey, u16>> {
        Ok(self.load_entry(char_id)?.unwrap_or_default())
    }

    /// One character's values, or `None` when nothing is stored for the
    /// character. Unknown keys and values the field cannot hold are dropped.
    pub fn load_entry(&self, char_id: u32) -> Result<Option<BTreeMap<ConfigKey, u16>>> {
        let Some(saved) = self.load_all()?.chars.remove(&char_id) else {
            return Ok(None);
        };
        let values = saved
            .into_iter()
            .filter_map(|(name, value)| {
                if name == MAP_ZOOM.name() {
                    let zoom = kuluu_render::hud::map_screen::MapZoom::from_thousandths(value);
                    return Some((MAP_ZOOM, zoom.thousandths()));
                }
                if name == SEARCH_AREA_ZONES.name() {
                    return Some((SEARCH_AREA_ZONES, value.min(1)));
                }
                let key = ConfigKey::from_name(&name)?;
                Some((key, key.admit(value)?))
            })
            .collect();
        Ok(Some(values))
    }

    /// Replaces one character's values and rewrites the file atomically. An
    /// unreadable file is left alone, so it never costs another character
    /// their values.
    pub fn save_for(&self, char_id: u32, values: &BTreeMap<ConfigKey, u16>) -> Result<()> {
        let mut all = self.load_all()?;
        all.chars.insert(
            char_id,
            values
                .iter()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that still holds settings this build no longer has loads, and they are dropped.
    #[test]
    fn a_removed_setting_in_an_old_file_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client-config.json");
        std::fs::write(
            &path,
            r#"{"version":1,"chars":{"7":{"background_aspect_ratio":5,"footstep_effects":0}},
                "shared":{"background_aspect_ratio":0}}"#,
        )
        .unwrap();
        let loaded = ConfigStore::new(&path).load_for(7).unwrap();
        assert_eq!(
            loaded,
            BTreeMap::from([(ConfigKey::new("footstep_effects"), 0)])
        );
    }
}
