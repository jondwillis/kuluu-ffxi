use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bevy::prelude::{App, DetectChanges, Local, Plugin, PreUpdate, Res, ResMut, Resource};
use kuluu_render::{Action, Bindings, KeyAssignments, KeyBind, Preset, SceneState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PersistedKeybinds {
    #[serde(default)]
    pub preset: Preset,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<Action, KeyBind>,

    /// The Key Assignment tables an earlier build saved for the whole
    /// install. A character with no entry in `characters` starts from them,
    /// so an upgrade keeps the player's keys.
    #[serde(default, skip_serializing_if = "KeyAssignments::is_default")]
    pub assignments: KeyAssignments,

    /// Config > Misc. 2 > Key Assignment tables by character id. The
    /// reference keeps them in each character's `USER` folder. Keyboard Size
    /// changes keep them, as the reference does.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters: BTreeMap<u32, KeyAssignments>,
}

impl PersistedKeybinds {
    /// The tables that apply to a character.
    pub fn assignments_for(&self, char_id: Option<u32>) -> &KeyAssignments {
        char_id
            .and_then(|id| self.characters.get(&id))
            .unwrap_or(&self.assignments)
    }

    /// The preset, then the character's Key Assignment tables, then the
    /// per-action overrides.
    pub fn bindings_for(&self, char_id: Option<u32>) -> Bindings {
        let mut bindings = self.preset.bindings();
        self.assignments_for(char_id)
            .apply(self.preset, &mut bindings);
        for (&action, &bind) in &self.overrides {
            bindings.insert(action, bind);
        }
        bindings
    }

    pub fn into_bindings(self) -> Bindings {
        self.bindings_for(None)
    }

    pub fn from_preset(preset: Preset) -> Self {
        Self {
            preset,
            overrides: BTreeMap::new(),
            assignments: KeyAssignments::default(),
            characters: BTreeMap::new(),
        }
    }
}

/// Keeps [`Bindings`] in step with the saved preset and the current
/// character's Key Assignment tables.
pub struct KeyAssignmentBindingsPlugin;

impl Plugin for KeyAssignmentBindingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, refresh_bindings);
    }
}

fn refresh_bindings(
    state: Option<Res<KeybindsStateRes>>,
    scene: Option<Res<SceneState>>,
    bindings: Option<ResMut<Bindings>>,
    mut applied_to: Local<Option<u32>>,
) {
    let (Some(state), Some(mut bindings)) = (state, bindings) else {
        return;
    };
    let char_id = scene.and_then(|scene| scene.snapshot.self_char_id);
    if !state.is_changed() && *applied_to == char_id {
        return;
    }
    *applied_to = char_id;
    *bindings = state.persisted.bindings_for(char_id);
}

/// Writes `keybinds.json` when the saved preset or tables change after startup. A failed save
/// is told to the player and retried at the next change.
pub fn persist_keybinds_on_change(
    state: Res<KeybindsStateRes>,
    mut last_saved: Local<Option<PersistedKeybinds>>,
    scene: Option<ResMut<SceneState>>,
) {
    if last_saved.is_none() {
        *last_saved = Some(state.persisted.clone());
        return;
    }
    if !state.is_changed() || last_saved.as_ref() == Some(&state.persisted) {
        return;
    }
    if let Err(e) = state.store.save(&state.persisted) {
        tracing::warn!(
            path = %state.store.path().display(),
            error = %e,
            "keybinds: failed to persist settings",
        );
        if let Some(mut scene) = scene {
            crate::view_native::text_input::push_system_chat_line(
                &mut scene,
                format!("/keybinds: save failed: {e}"),
            );
        }
        return;
    }
    *last_saved = Some(state.persisted.clone());
}

#[derive(Debug, Clone)]
pub struct KeybindsStore {
    path: PathBuf,
}

#[derive(Resource, Debug, Clone)]
pub struct KeybindsStateRes {
    pub store: KeybindsStore,
    pub persisted: PersistedKeybinds,
}

impl KeybindsStateRes {
    /// Selects `preset` and drops per-action overrides. The Key Assignment
    /// tables stay.
    pub fn apply_preset(&mut self, preset: Preset) -> Bindings {
        let assignments = std::mem::take(&mut self.persisted.assignments);
        let characters = std::mem::take(&mut self.persisted.characters);
        self.persisted = PersistedKeybinds {
            assignments,
            characters,
            ..PersistedKeybinds::from_preset(preset)
        };
        self.persisted.clone().into_bindings()
    }

    /// Replaces a character's Key Assignment tables. With no character,
    /// replaces the install's starting tables.
    pub fn set_assignments(&mut self, char_id: Option<u32>, assignments: KeyAssignments) {
        if *self.persisted.assignments_for(char_id) == assignments {
            return;
        }
        match char_id {
            None => self.persisted.assignments = assignments,
            // With nothing to fall back to, a reset character saves nothing.
            Some(id) if assignments.is_default() && self.persisted.assignments.is_default() => {
                self.persisted.characters.remove(&id);
            }
            Some(id) => {
                self.persisted.characters.insert(id, assignments);
            }
        }
    }

    pub fn apply_reset(&mut self) -> Bindings {
        let preset = self.persisted.preset;
        self.apply_preset(preset)
    }
}

impl KeybindsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("keybinds.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Option<PersistedKeybinds>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                let kb: PersistedKeybinds = serde_json::from_slice(&bytes)
                    .with_context(|| format!("parse {}", self.path.display()))?;
                Ok(Some(kb))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    pub fn save(&self, kb: &PersistedKeybinds) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(kb).context("serialize keybinds")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

pub fn load_or_default() -> (Bindings, PersistedKeybinds) {
    let path = match KeybindsStore::default_path() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "keybinds: no config dir; using the default Compact 2 layout");
            let kb = PersistedKeybinds::from_preset(Preset::FIRST_RUN);
            return (kb.clone().into_bindings(), kb);
        }
    };
    load_or_default_from(&KeybindsStore::new(path))
}

/// The bindings `store` holds, or the first-run layout when its file is missing or damaged. A
/// damaged file is set aside so the next save cannot replace it.
pub fn load_or_default_from(store: &KeybindsStore) -> (Bindings, PersistedKeybinds) {
    match store.load() {
        Ok(Some(kb)) => (kb.clone().into_bindings(), kb),
        Ok(None) => {
            let kb = PersistedKeybinds::from_preset(Preset::FIRST_RUN);
            (kb.clone().into_bindings(), kb)
        }
        Err(e) => {
            crate::atomic_file::set_aside_damaged(store.path(), "keybinds", &e);
            let kb = PersistedKeybinds::from_preset(Preset::FIRST_RUN);
            (kb.clone().into_bindings(), kb)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::KeyCode;
    use kuluu_render::{KeyBind, Modifiers};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let mut p = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        p.push(format!(
            "ffxi-keybinds-store-{}-{stamp}.json",
            std::process::id()
        ));
        p
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = KeybindsStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/keybinds.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn load_missing_returns_none() {
        let store = KeybindsStore::new(tmp_path());
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn save_and_load_roundtrip_with_overrides() {
        let store = KeybindsStore::new(tmp_path());
        let mut overrides = BTreeMap::new();
        overrides.insert(Action::MoveForward, KeyBind::new(KeyCode::ArrowUp));
        overrides.insert(
            Action::TargetParty2,
            KeyBind::with(KeyCode::Digit2, Modifiers::CTRL),
        );
        let kb = PersistedKeybinds {
            preset: Preset::Custom,
            overrides,
            ..Default::default()
        };
        store.save(&kb).unwrap();

        let loaded = store.load().unwrap().expect("present after save");
        assert_eq!(loaded, kb);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn save_and_load_preset_only() {
        let store = KeybindsStore::new(tmp_path());
        let kb = PersistedKeybinds::from_preset(Preset::Standard);
        store.save(&kb).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.preset, Preset::Standard);
        assert!(loaded.overrides.is_empty());
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn into_bindings_layers_overrides_on_preset() {
        let mut overrides = BTreeMap::new();
        overrides.insert(Action::MoveForward, KeyBind::new(KeyCode::ArrowUp));
        let kb = PersistedKeybinds {
            preset: Preset::Compact2,
            overrides,
            ..Default::default()
        };
        let bindings = kb.into_bindings();

        assert_eq!(
            bindings.get(Action::MoveForward),
            Some(KeyBind::new(KeyCode::ArrowUp))
        );

        assert_eq!(
            bindings.get(Action::RotateLeft),
            Some(KeyBind::new(KeyCode::KeyQ))
        );
    }

    #[test]
    fn bindings_follow_the_saved_tables_of_the_character_in_play() {
        use kuluu_render::AssignList;
        let row = &AssignList::Movement.all_rows()[0];
        let mut table = KeyAssignments::default();
        assert!(table.press(AssignList::Movement, row, KeyCode::KeyO));
        let mut persisted = PersistedKeybinds::from_preset(Preset::Compact2);
        persisted.characters.insert(7, table);

        let mut app = App::new();
        app.add_plugins(KeyAssignmentBindingsPlugin)
            .init_resource::<SceneState>()
            .insert_resource(persisted.clone().into_bindings())
            .insert_resource(KeybindsStateRes {
                store: KeybindsStore::new(tmp_path()),
                persisted,
            });
        let moves_on = |app: &App, key| {
            app.world()
                .resource::<Bindings>()
                .matches_keycode(Action::MoveForward, key)
        };
        app.update();
        assert!(moves_on(&app, KeyCode::KeyW));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(7);
        app.update();
        assert!(moves_on(&app, KeyCode::KeyO));
        assert!(!moves_on(&app, KeyCode::KeyW));
    }

    #[test]
    fn empty_overrides_omitted_from_json() {
        let kb = PersistedKeybinds::from_preset(Preset::Compact2);
        let json = serde_json::to_string(&kb).unwrap();

        assert!(!json.contains("overrides"), "got: {json}");
        assert!(!json.contains("assignments"), "got: {json}");
    }

    #[test]
    fn assignments_persist_and_survive_a_preset_change() {
        use kuluu_render::AssignList;
        let store = KeybindsStore::new(tmp_path());
        let mut state = KeybindsStateRes {
            store: store.clone(),
            persisted: PersistedKeybinds::from_preset(Preset::Compact1),
        };
        let mut table = KeyAssignments::default();
        let row = &AssignList::Movement.all_rows()[8];
        assert!(table.press(AssignList::Movement, row, KeyCode::KeyP));
        state.set_assignments(None, table.clone());
        store.save(&state.persisted).unwrap();
        assert_eq!(store.load().unwrap().unwrap().assignments, table);

        state.apply_preset(Preset::Compact2);
        store.save(&state.persisted).unwrap();
        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.preset, Preset::Compact2);
        assert_eq!(loaded.assignments, table, "Keyboard Size keeps the tables");

        state.set_assignments(None, KeyAssignments::default());
        store.save(&state.persisted).unwrap();
        let json = std::fs::read_to_string(store.path()).unwrap();
        assert!(!json.contains("assignments"), "got: {json}");
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn each_character_keeps_its_own_assignments() {
        use kuluu_render::AssignList;
        let store = KeybindsStore::new(tmp_path());
        let mut state = KeybindsStateRes {
            store: store.clone(),
            persisted: PersistedKeybinds::from_preset(Preset::Compact1),
        };
        let row = &AssignList::Commands.all_rows()[0];
        let mut table = KeyAssignments::default();
        assert!(table.press(AssignList::Commands, row, KeyCode::KeyG));
        state.set_assignments(Some(7), table.clone());
        state.apply_preset(Preset::Compact2);
        store.save(&state.persisted).unwrap();

        let loaded = store.load().unwrap().unwrap();
        assert_eq!(loaded.assignments_for(Some(7)), &table);
        assert!(loaded.assignments_for(Some(8)).is_default());

        state.set_assignments(Some(7), KeyAssignments::default());
        store.save(&state.persisted).unwrap();
        assert!(store.load().unwrap().unwrap().characters.is_empty());
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn a_table_saved_for_the_whole_install_starts_each_character() {
        use kuluu_render::AssignList;
        let row = &AssignList::Commands.all_rows()[0];
        let store = KeybindsStore::new(tmp_path());
        std::fs::write(
            store.path(),
            br#"{"preset":"Compact2","assignments":{"commands":{"attack":"KeyG"}}}"#,
        )
        .unwrap();
        let mut state = KeybindsStateRes {
            store: store.clone(),
            persisted: store.load().unwrap().unwrap(),
        };
        let key = |state: &KeybindsStateRes, id| {
            state
                .persisted
                .assignments_for(Some(id))
                .key(AssignList::Commands, row)
        };
        assert_eq!(key(&state, 7), Some(KeyCode::KeyG));

        state.set_assignments(Some(7), KeyAssignments::default());
        store.save(&state.persisted).unwrap();
        state.persisted = store.load().unwrap().unwrap();
        assert_eq!(key(&state, 7), row.default, "a reset stays reset");
        assert_eq!(key(&state, 8), Some(KeyCode::KeyG));
        std::fs::remove_file(store.path()).ok();
    }
}
