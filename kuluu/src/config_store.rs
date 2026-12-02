//! Config field values that no consuming plugin owns yet, kept per character
//! in `client-config.json` beside the other client settings, as the option
//! store keeps the option commands. Whether the reference keeps these fields
//! per character is unobserved.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use kuluu_render::hud::config_page::ConfigKey;
use serde::{Deserialize, Serialize};

pub const CONFIG_FILE_VERSION: u32 = 1;

/// The Map owns this setting. It shares the character's configuration file.
pub(crate) const MAP_ZOOM: ConfigKey = ConfigKey::new("map_zoom");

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

    /// One character's values. Unknown keys and values the field cannot hold
    /// are dropped.
    pub fn load_for(&self, char_id: u32) -> Result<BTreeMap<ConfigKey, u16>> {
        let saved = self.load_all()?.chars.remove(&char_id).unwrap_or_default();
        Ok(saved
            .into_iter()
            .filter_map(|(name, value)| {
                if name == MAP_ZOOM.name() {
                    let zoom = kuluu_render::hud::map_screen::MapZoom::from_thousandths(value);
                    return Some((MAP_ZOOM, zoom.thousandths()));
                }
                let key = ConfigKey::from_name(&name)?;
                Some((key, key.admit(value)?))
            })
            .collect())
    }

    /// Replaces one character's values and rewrites the file atomically. An
    /// unreadable file is left alone, so it never costs another character
    /// their values.
    pub fn save_for(&self, char_id: u32, values: &BTreeMap<ConfigKey, u16>) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = CONFIG_FILE_VERSION;
        all.chars.insert(
            char_id,
            values
                .iter()
                .map(|(key, value)| (key.name().to_owned(), *value))
                .collect(),
        );
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create dir {}", parent.display()))?;
        }
        let bytes = serde_json::to_vec_pretty(&all).context("serialize Config values")?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, &bytes).with_context(|| format!("write {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path)
            .with_context(|| format!("rename {} → {}", tmp.display(), self.path.display()))?;
        Ok(())
    }
}
