//! Per-character settings backup slots, the store behind the character
//! list's Settings Management.
//!
//! The reference copied a character's macro, option and Config files into
//! one slot file and back, and its reset removed the character's settings
//! folder (docs/lobby-session-paired-observations-20261128.json). Kuluu
//! keeps those settings in per-character entries of its JSON stores and in
//! the macro files under the install's `USER` folder. A slot holds a copy of
//! each, so a load can give one character's settings to another.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const BACKUP_FILE_VERSION: u32 = 1;

/// The JSON stores a slot copies, by file name under the config folder.
/// Item order and style lock stay out: whether the reference slot carried
/// them is unobserved.
pub const STORE_FILES: [&str; 3] = ["client-options.json", "client-config.json", "markers.json"];

/// A local storage slot. The reference's Server slot has no Kuluu
/// counterpart and reports that it cannot save or load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    A,
    B,
    C,
    D,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::A, Slot::B, Slot::C, Slot::D];

    pub fn letter(self) -> char {
        match self {
            Slot::A => 'A',
            Slot::B => 'B',
            Slot::C => 'C',
            Slot::D => 'D',
        }
    }
}

/// One saved slot.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SettingsBackup {
    pub version: u32,
    /// The character whose settings were saved.
    pub name: String,
    /// Local Unix seconds of the save.
    pub saved_at: i64,
    /// Each store's entry for the character, by file name.
    #[serde(default)]
    pub stores: BTreeMap<String, Value>,
    /// The macro files from the character's `USER` folder, by file name.
    #[serde(default)]
    pub macro_files: BTreeMap<String, Vec<u8>>,
}

/// Where the slots, stores and macro folders live.
#[derive(Debug, Clone)]
pub struct SettingsPaths {
    /// Folder of the JSON stores ([`STORE_FILES`]).
    pub config_dir: PathBuf,
    /// Folder that holds the slot files.
    pub slot_dir: PathBuf,
    /// The game install whose `USER` folder holds macro files, if known.
    pub install: Option<PathBuf>,
}

impl SettingsPaths {
    /// The user's config folder, with slots in its `settings-slots` folder.
    pub fn default_for(install: Option<PathBuf>) -> Result<Self> {
        let config_dir = kuluu_session::config_dir::config_file("settings-slots")?
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| anyhow!("config folder has no parent"))?;
        Ok(Self {
            slot_dir: config_dir.join("settings-slots"),
            config_dir,
            install,
        })
    }

    fn slot_path(&self, slot: Slot) -> PathBuf {
        self.slot_dir
            .join(format!("slot-{}.json", slot.letter().to_ascii_lowercase()))
    }

    fn user_dir(&self, char_id: u32) -> Option<PathBuf> {
        self.install
            .as_deref()
            .map(|install| crate::macro_store::user_dir(install, char_id))
    }
}

/// The saved slot, or `None` when it is empty.
pub fn read_slot(paths: &SettingsPaths, slot: Slot) -> Result<Option<SettingsBackup>> {
    let path = paths.slot_path(slot);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let backup: SettingsBackup =
        serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))?;
    if backup.version > BACKUP_FILE_VERSION {
        return Err(anyhow!(
            "{} has settings backup version {}, this build reads up to {BACKUP_FILE_VERSION}",
            path.display(),
            backup.version
        ));
    }
    Ok(Some(backup))
}

/// Saves `char_id`'s settings into `slot` under `name`.
pub fn save_slot(
    paths: &SettingsPaths,
    slot: Slot,
    char_id: u32,
    name: &str,
    saved_at: i64,
) -> Result<()> {
    let mut stores = BTreeMap::new();
    for file in STORE_FILES {
        if let Some(entry) = read_char_entry(&paths.config_dir.join(file), char_id)? {
            stores.insert(file.to_owned(), entry);
        }
    }
    let mut macro_files = BTreeMap::new();
    if let Some(dir) = paths.user_dir(char_id) {
        for (file, bytes) in read_macro_files(&dir)? {
            macro_files.insert(file, bytes);
        }
    }
    let backup = SettingsBackup {
        version: BACKUP_FILE_VERSION,
        name: name.to_owned(),
        saved_at,
        stores,
        macro_files,
    };
    let bytes = serde_json::to_vec(&backup).context("serialize settings backup")?;
    write_atomically(&paths.slot_path(slot), &bytes)
}

/// Replaces `char_id`'s settings with the slot's. `Ok(false)` when the slot
/// is empty.
pub fn load_slot(paths: &SettingsPaths, slot: Slot, char_id: u32) -> Result<bool> {
    let Some(backup) = read_slot(paths, slot)? else {
        return Ok(false);
    };
    for file in STORE_FILES {
        let path = paths.config_dir.join(file);
        write_char_entry(&path, char_id, backup.stores.get(file).cloned())?;
    }
    if let Some(dir) = paths.user_dir(char_id) {
        for (file, _) in read_macro_files(&dir)? {
            std::fs::remove_file(dir.join(&file))
                .with_context(|| format!("remove {}", dir.join(&file).display()))?;
        }
        for (file, bytes) in &backup.macro_files {
            if !is_macro_file(file) {
                continue;
            }
            write_atomically(&dir.join(file), bytes)?;
        }
    }
    Ok(true)
}

/// Removes `char_id`'s settings, so its next login starts from defaults.
/// `Ok(false)` when there was nothing to remove.
pub fn reset_settings(paths: &SettingsPaths, char_id: u32) -> Result<bool> {
    let mut removed = false;
    for file in STORE_FILES {
        let path = paths.config_dir.join(file);
        if read_char_entry(&path, char_id)?.is_some() {
            write_char_entry(&path, char_id, None)?;
            removed = true;
        }
    }
    if let Some(dir) = paths.user_dir(char_id) {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).with_context(|| format!("remove {}", dir.display()))?;
            removed = true;
        }
    }
    Ok(removed)
}

/// Macro set files (`mcr.dat`, `mcr1.dat`...) and book names (`mcr.ttl`,
/// `mcr_2.ttl`).
fn is_macro_file(name: &str) -> bool {
    let Some(stem) = name.strip_prefix("mcr") else {
        return false;
    };
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    match stem.rsplit_once('.') {
        Some((n, "dat")) => digits(n),
        Some(("" | "_2", "ttl")) => true,
        _ => false,
    }
}

fn read_macro_files(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("read {}", dir.display())),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_macro_file(&name) && entry.file_type()?.is_file() {
            files.push((name, std::fs::read(entry.path())?));
        }
    }
    files.sort();
    Ok(files)
}

/// The character's entry in a store file shaped `{"chars": {"<id>": ...}}`.
fn read_char_entry(path: &Path, char_id: u32) -> Result<Option<Value>> {
    Ok(read_store(path)?.and_then(|mut doc| {
        doc.get_mut("chars")
            .and_then(Value::as_object_mut)
            .and_then(|chars| chars.remove(&char_id.to_string()))
    }))
}

/// Sets or removes the character's entry and keeps every other character's.
/// Refuses to write when the existing file cannot be parsed.
fn write_char_entry(path: &Path, char_id: u32, entry: Option<Value>) -> Result<()> {
    let existing = read_store(path)?;
    if existing.is_none() && entry.is_none() {
        return Ok(());
    }
    let mut doc = existing.unwrap_or_else(|| serde_json::json!({ "version": 1, "chars": {} }));
    let object = doc
        .as_object_mut()
        .ok_or_else(|| anyhow!("{} is not a JSON object", path.display()))?;
    let chars = object
        .entry("chars")
        .or_insert_with(|| Value::Object(Default::default()))
        .as_object_mut()
        .ok_or_else(|| anyhow!("{} has no chars object", path.display()))?;
    match entry {
        Some(entry) => {
            chars.insert(char_id.to_string(), entry);
        }
        None => {
            chars.remove(&char_id.to_string());
        }
    }
    let bytes = serde_json::to_vec_pretty(&doc).context("serialize store")?;
    write_atomically(path, &bytes)
}

fn read_store(path: &Path) -> Result<Option<Value>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .with_context(|| format!("parse {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// Writes a temporary file and renames it, so a failed write never leaves a
/// partial file.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create dir {}", parent.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .with_context(|| format!("rename {} to {}", tmp.display(), path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(root: &Path) -> SettingsPaths {
        SettingsPaths {
            config_dir: root.join("config"),
            slot_dir: root.join("config/settings-slots"),
            install: Some(root.join("game")),
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn entry(paths: &SettingsPaths, file: &str, id: u32) -> Option<Value> {
        read_char_entry(&paths.config_dir.join(file), id).unwrap()
    }

    /// Two characters with their own options and macros: 26 and 27.
    fn fixture(root: &Path) -> SettingsPaths {
        let paths = paths(root);
        write(
            &paths.config_dir.join("client-options.json"),
            r#"{"version":1,"chars":{"26":{"ignorepet":true},"27":{"ignorepet":false}}}"#,
        );
        write(
            &paths.config_dir.join("client-config.json"),
            r#"{"version":1,"chars":{"26":{"groundtargetst":5}}}"#,
        );
        let user = |id| crate::macro_store::user_dir(&root.join("game"), id);
        write(&user(26).join("mcr.dat"), "set-26");
        write(&user(26).join("mcr.ttl"), "books-26");
        write(&user(26).join("timestamp.dat"), "kept");
        write(&user(27).join("mcr3.dat"), "old-27");
        paths
    }

    #[test]
    fn a_slot_carries_one_characters_settings_to_another() {
        let root = tempfile::tempdir().unwrap();
        let paths = fixture(root.path());
        assert!(read_slot(&paths, Slot::A).unwrap().is_none());
        save_slot(&paths, Slot::A, 26, "Lobbyrone", 1_764_326_217).unwrap();
        let saved = read_slot(&paths, Slot::A).unwrap().unwrap();
        assert_eq!(saved.name, "Lobbyrone");
        assert_eq!(
            saved.macro_files.keys().collect::<Vec<_>>(),
            ["mcr.dat", "mcr.ttl"]
        );

        assert!(load_slot(&paths, Slot::A, 27).unwrap());
        assert_eq!(
            entry(&paths, "client-options.json", 27),
            Some(serde_json::json!({"ignorepet": true}))
        );
        assert_eq!(
            entry(&paths, "client-config.json", 27),
            Some(serde_json::json!({"groundtargetst": 5}))
        );
        let user27 = crate::macro_store::user_dir(&root.path().join("game"), 27);
        assert_eq!(std::fs::read(user27.join("mcr.dat")).unwrap(), b"set-26");
        assert!(
            !user27.join("mcr3.dat").exists(),
            "old macro sets are replaced"
        );
        assert_eq!(
            entry(&paths, "client-options.json", 26),
            Some(serde_json::json!({"ignorepet": true})),
            "the source keeps its own settings"
        );
    }

    #[test]
    fn loading_an_empty_slot_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let paths = fixture(root.path());
        assert!(!load_slot(&paths, Slot::B, 27).unwrap());
        assert_eq!(
            entry(&paths, "client-options.json", 27),
            Some(serde_json::json!({"ignorepet": false}))
        );
    }

    #[test]
    fn reset_removes_only_the_selected_character() {
        let root = tempfile::tempdir().unwrap();
        let paths = fixture(root.path());
        assert!(reset_settings(&paths, 26).unwrap());
        assert_eq!(entry(&paths, "client-options.json", 26), None);
        assert_eq!(entry(&paths, "client-config.json", 26), None);
        assert!(!crate::macro_store::user_dir(&root.path().join("game"), 26).exists());
        assert_eq!(
            entry(&paths, "client-options.json", 27),
            Some(serde_json::json!({"ignorepet": false}))
        );
        assert!(
            !reset_settings(&paths, 26).unwrap(),
            "nothing left to remove"
        );
    }

    #[test]
    fn an_unreadable_store_is_never_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let paths = fixture(root.path());
        save_slot(&paths, Slot::A, 26, "Lobbyrone", 0).unwrap();
        write(&paths.config_dir.join("client-config.json"), "{not json");
        assert!(load_slot(&paths, Slot::A, 27).is_err());
        assert_eq!(
            std::fs::read_to_string(paths.config_dir.join("client-config.json")).unwrap(),
            "{not json"
        );
    }

    #[test]
    fn only_macro_files_count() {
        for name in ["mcr.dat", "mcr12.dat", "mcr.ttl", "mcr_2.ttl"] {
            assert!(is_macro_file(name), "{name}");
        }
        for name in [
            "timestamp.dat",
            "mcr.sys",
            "mcrx.dat",
            "mcr_3.ttl",
            "cnf.dat",
        ] {
            assert!(!is_macro_file(name), "{name}");
        }
    }
}
