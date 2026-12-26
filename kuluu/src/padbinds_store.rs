use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bevy::input::gamepad::GamepadButton;
use bevy::prelude::{DetectChanges, Local, Res, Resource};
use kuluu_render::{PadAction, PadBindings};
use serde::{Deserialize, Serialize};

/// Sparse overrides layered on the retail default layout, so the shipped
/// defaults can evolve without being frozen into saved files. `None` in
/// `overrides` unbinds the action (retail padsin's `-1`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PersistedPadBinds {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<PadAction, Option<GamepadButton>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stick_deadzone: Option<f32>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invert_camera_y: Option<bool>,
}

impl PersistedPadBinds {
    /// The differences of `bindings` from the retail layout.
    pub fn from_bindings(bindings: &PadBindings) -> Self {
        let retail = PadBindings::retail();
        let overrides = retail
            .iter()
            .chain(bindings.iter())
            .map(|(action, _)| action)
            .filter(|&action| bindings.button(action) != retail.button(action))
            .map(|action| (action, bindings.button(action)))
            .collect();
        Self {
            overrides,
            stick_deadzone: (bindings.stick_deadzone != retail.stick_deadzone)
                .then_some(bindings.stick_deadzone),
            invert_camera_y: (bindings.invert_camera_y != retail.invert_camera_y)
                .then_some(bindings.invert_camera_y),
        }
    }

    pub fn into_bindings(self) -> PadBindings {
        let mut bindings = PadBindings::retail();
        for (action, button) in self.overrides {
            bindings.set(action, button);
        }
        if let Some(dz) = self.stick_deadzone {
            bindings.stick_deadzone = dz.clamp(0.0, 0.9);
        }
        if let Some(inv) = self.invert_camera_y {
            bindings.invert_camera_y = inv;
        }
        bindings
    }
}

#[derive(Debug, Clone)]
pub struct PadBindsStore {
    path: PathBuf,
}

impl PadBindsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("gamepad.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Option<PersistedPadBinds>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                let pb: PersistedPadBinds = serde_json::from_slice(&bytes)
                    .with_context(|| format!("parse {}", self.path.display()))?;
                Ok(Some(pb))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    pub fn save(&self, pb: &PersistedPadBinds) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(pb).context("serialize pad bindings")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

/// The store of `gamepad.json`, the only thing that writes it.
#[derive(Resource, Debug, Clone)]
pub struct PadBindsStoreRes(pub PadBindsStore);

pub fn load_or_default() -> (PadBindings, PadBindsStore) {
    let path = match PadBindsStore::default_path() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "padbinds: no config dir; using retail defaults");
            return (
                PadBindings::retail(),
                PadBindsStore::new(std::env::temp_dir().join("ffxi-gamepad.json")),
            );
        }
    };
    let store = PadBindsStore::new(path);
    (load_or_default_from(&store), store)
}

/// The bindings `store` holds, or the retail layout when its file is missing or damaged. A
/// damaged file is set aside so the next save cannot replace it.
pub fn load_or_default_from(store: &PadBindsStore) -> PadBindings {
    match store.load() {
        Ok(Some(pb)) => pb.into_bindings(),
        Ok(None) => PadBindings::retail(),
        Err(e) => {
            crate::atomic_file::set_aside_damaged(store.path(), "padbinds", &e);
            PadBindings::retail()
        }
    }
}

/// Writes `gamepad.json` when the bindings change after startup.
pub fn persist_padbinds_on_change(
    bindings: Res<PadBindings>,
    store: Res<PadBindsStoreRes>,
    mut last_saved: Local<Option<PadBindings>>,
) {
    if last_saved.is_none() {
        *last_saved = Some(bindings.clone());
        return;
    }
    if !bindings.is_changed() || last_saved.as_ref() == Some(&*bindings) {
        return;
    }
    if let Err(e) = store.0.save(&PersistedPadBinds::from_bindings(&bindings)) {
        tracing::warn!(
            path = %store.0.path().display(),
            error = %e,
            "padbinds: failed to persist bindings",
        );
        return;
    }
    *last_saved = Some(bindings.clone());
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
            "ffxi-padbinds-store-{}-{stamp}.json",
            std::process::id()
        ));
        p
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = PadBindsStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/gamepad.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn save_and_load_roundtrip_with_overrides() {
        let store = PadBindsStore::new(tmp_path());
        let mut overrides = BTreeMap::new();
        overrides.insert(PadAction::OpenChat, Some(GamepadButton::Start));
        overrides.insert(PadAction::Screenshot, None);
        let pb = PersistedPadBinds {
            overrides,
            stick_deadzone: Some(0.3),
            invert_camera_y: Some(true),
        };
        store.save(&pb).unwrap();

        let loaded = store.load().unwrap().expect("present after save");
        assert_eq!(loaded, pb);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn into_bindings_layers_on_retail_defaults() {
        let mut overrides = BTreeMap::new();
        overrides.insert(PadAction::OpenChat, Some(GamepadButton::Start));
        overrides.insert(PadAction::Screenshot, None);
        let pb = PersistedPadBinds {
            overrides,
            stick_deadzone: Some(0.3),
            invert_camera_y: None,
        };
        let b = pb.into_bindings();

        assert_eq!(b.button(PadAction::OpenChat), Some(GamepadButton::Start));
        assert_eq!(b.button(PadAction::Screenshot), None);
        assert_eq!(b.button(PadAction::Confirm), Some(GamepadButton::South));
        assert_eq!(b.stick_deadzone, 0.3);
        assert!(!b.invert_camera_y);
    }

    #[test]
    fn saved_differences_rebuild_the_same_bindings() {
        let mut bindings = PadBindings::retail();
        bindings.set(PadAction::Logout, None);
        bindings.set(PadAction::TargetNearbyNpc, Some(GamepadButton::Start));
        let saved = PersistedPadBinds::from_bindings(&bindings);
        assert_eq!(saved.overrides.len(), 2);
        assert_eq!(saved.into_bindings(), bindings);
        assert_eq!(
            PersistedPadBinds::from_bindings(&PadBindings::retail()),
            PersistedPadBinds::default()
        );
    }

    #[test]
    fn empty_file_shape_omits_all_fields() {
        let pb = PersistedPadBinds::default();
        let json = serde_json::to_string(&pb).unwrap();
        assert_eq!(json, "{}", "got: {json}");
    }
}
