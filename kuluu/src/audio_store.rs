use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bevy::prelude::{DetectChanges, Res, Resource};
use kuluu_render::audio::AudioMuteState;
use kuluu_render::hud::config_page::ConfigKey;

/// Resource holding the on-disk audio settings store, so the persist system
/// can look up the target path when it needs to flush a change.
///
/// Mirrors [`crate::graphics_store::GraphicsStateRes`] deliberately — same
/// shape, same lifecycle. If you touch one, keep the other honest.
#[derive(Resource, Debug, Clone)]
pub struct AudioStateRes {
    pub store: AudioStore,
}

#[derive(Debug, Clone)]
pub struct AudioStore {
    path: PathBuf,
}

impl AudioStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Config file location — `audio.json` alongside `graphics.json` under the
    /// same player-facing config dir.
    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("audio.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Option<AudioMuteState>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                let state = parse_audio_state(&bytes)
                    .with_context(|| format!("parse {}", self.path.display()))?;
                Ok(Some(state))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    /// The client-wide Config volumes that an older build saved here, as
    /// Config levels. A character that the older build stored takes these once
    /// ([`crate::config_store`]); a missing or damaged file has none.
    pub fn legacy_volumes(&self) -> BTreeMap<ConfigKey, u16> {
        let file = self.json();
        LEGACY_VOLUME_KEYS
            .into_iter()
            .filter_map(|(name, key)| {
                let gain = file.get(name)?.as_f64().filter(|g| g.is_finite())?;
                Some((key, (gain.clamp(0.0, 1.0) * 100.0).round() as u16))
            })
            .collect()
    }

    fn json(&self) -> serde_json::Value {
        std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Atomic write via `write to .tmp -> rename`, matching the graphics store.
    /// A crash mid-save leaves the previous good file in place.
    /// The older client-wide volumes stay as they are in the file, for a
    /// character that has not logged in since they moved.
    pub fn save(&self, state: &AudioMuteState) -> Result<()> {
        let mut file = serde_json::to_value(state).context("serialize audio settings")?;
        let old = self.json();
        for (name, _) in LEGACY_VOLUME_KEYS {
            if let (Some(value), Some(fields)) = (old.get(name), file.as_object_mut()) {
                fields.insert(name.to_owned(), value.clone());
            }
        }
        let bytes = serde_json::to_vec_pretty(&file).context("serialize audio settings")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

/// The `audio.json` fields of the Config volumes before they became settings of
/// a character.
const LEGACY_VOLUME_KEYS: [(&str, ConfigKey); 2] = [
    ("music", ConfigKey::MUSIC_VOLUME),
    ("effects", ConfigKey::EFFECTS_VOLUME),
];

/// Parse `audio.json` leniently, field by field: one malformed value (a
/// hand-edited typo) defaults just that field instead of resetting the whole
/// store — which the persist system would then overwrite on the next change,
/// destroying every other valid setting. A syntactically broken document still
/// fails outright; there is nothing to salvage from it.
///
/// `master` is clamped to 0..=1 (and NaN rejected) on the way in: a persisted
/// `"master": 100` would otherwise be a 100x gain while the menu display —
/// which clamps — still shows 100%.
fn parse_audio_state(bytes: &[u8]) -> Result<AudioMuteState> {
    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    let mut state = AudioMuteState::default();
    if let Some(bgm) = v.get("bgm").and_then(|x| x.as_bool()) {
        state.bgm = bgm;
    }
    if let Some(sfx) = v.get("sfx").and_then(|x| x.as_bool()) {
        state.sfx = sfx;
    }
    if let Some(master) = v
        .get("master")
        .and_then(|x| x.as_f64())
        .map(|m| m as f32)
        .filter(|m| m.is_finite())
    {
        state.master = master.clamp(0.0, 1.0);
    }
    Ok(state)
}

/// Load persisted audio state or fall back to defaults. Same signature as
/// [`crate::graphics_store::load_or_default`].
pub fn load_or_default() -> (AudioMuteState, AudioStore) {
    let path = match AudioStore::default_path() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "audio: no config dir; using unmuted defaults");
            return (
                AudioMuteState::default(),
                AudioStore::new(std::env::temp_dir().join("ffxi-audio.json")),
            );
        }
    };
    let store = AudioStore::new(path);
    (load_or_default_from(&store), store)
}

/// The state `store` holds, or the defaults when its file is missing or damaged. A damaged file
/// is set aside so the next save cannot replace it.
pub fn load_or_default_from(store: &AudioStore) -> AudioMuteState {
    match store.load() {
        Ok(Some(state)) => state,
        Ok(None) => AudioMuteState::default(),
        Err(e) => {
            crate::atomic_file::set_aside_damaged(store.path(), "audio", &e);
            AudioMuteState::default()
        }
    }
}

/// Persist system: flushes `AudioMuteState` to disk whenever it changes.
/// Registered on `Update`, as `persist_graphics_on_change` is. Bevy's
/// change detection fires exactly once per mutation regardless of how many
/// systems set the same value, so this is idempotent and cheap.
pub fn persist_audio_on_change(state: Res<AudioMuteState>, store: Res<AudioStateRes>) {
    if !state.is_changed() {
        return;
    }
    if let Err(e) = store.store.save(&state) {
        tracing::warn!(
            path = %store.store.path().display(),
            error = %e,
            "audio: failed to persist settings",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let mut p = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        p.push(format!(
            "ffxi-audio-store-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ));
        p
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = AudioStore::default_path().unwrap();
        assert!(path.ends_with("kuluu/audio.json"), "got {}", path.display());
    }

    #[test]
    fn roundtrips_mute_state() {
        let path = tmp_path();
        let store = AudioStore::new(&path);
        let s1 = AudioMuteState {
            bgm: true,
            sfx: false,
            ..Default::default()
        };
        store.save(&s1).unwrap();
        let s2 = store.load().unwrap().unwrap();
        assert_eq!(s1, s2);
        let _ = std::fs::remove_file(&path);
    }

    /// An older file's volumes are offered to characters, never applied to the
    /// client, and survive the client's own saves.
    #[test]
    fn old_client_wide_volumes_stay_in_the_file() {
        let path = tmp_path();
        std::fs::write(&path, br#"{"master": 0.5, "music": 0.4, "effects": 0.92}"#).unwrap();
        let store = AudioStore::new(&path);
        let state = store.load().unwrap().expect("present");
        assert_eq!((state.music, state.effects), (1.0, 1.0));
        store
            .save(&AudioMuteState {
                music: 0.1,
                effects: 0.2,
                ..state
            })
            .unwrap();
        assert_eq!(
            store.legacy_volumes(),
            BTreeMap::from([
                (ConfigKey::MUSIC_VOLUME, 40),
                (ConfigKey::EFFECTS_VOLUME, 92)
            ])
        );
        assert_eq!(store.load().unwrap().expect("present").master, 0.5);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn missing_file_is_none() {
        let store = AudioStore::new(tmp_path());
        assert!(store.load().unwrap().is_none());
    }

    /// One malformed field must default just that field — not reset the whole
    /// store (which persist would then overwrite, destroying valid settings) —
    /// and an out-of-range master must clamp instead of becoming 100x gain.
    #[test]
    fn load_salvages_one_bad_field_and_clamps_master() {
        let path = tmp_path();
        std::fs::write(&path, br#"{"bgm": true, "sfx": "yes", "master": 100}"#).unwrap();
        let s = AudioStore::new(&path).load().unwrap().expect("present");
        assert!(s.bgm, "valid field survives a bad neighbour");
        assert!(!s.sfx, "malformed sfx falls back to default (unmuted)");
        assert_eq!(
            s.master, 1.0,
            "master clamps into 0..=1 instead of 100x gain"
        );
    }

    /// A `NaN` master means a corrupt/failed write (our own save() can't
    /// emit one; serde_json rejects non-finite f32 on serialize), so the whole
    /// document is rejected: load returns Err, callers fall back to defaults.
    #[test]
    fn load_rejects_invalid_json_master() {
        let path = tmp_path();
        std::fs::write(&path, br#"{"master": NaN}"#).unwrap();
        assert!(AudioStore::new(&path).load().is_err());
        let _ = std::fs::remove_file(path);
    }
}
