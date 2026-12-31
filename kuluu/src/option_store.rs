use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, ResMut, Resource, Update};
use serde::{Deserialize, Serialize};

use crate::deferred_write::DeferredWrite;
use crate::view_native::client_options::{
    ClientOptions, JobMasteryRecordHandle, KeptOptions, OptionCommandSet, OptionConsumers,
    SavedOptions,
};

pub const OPTION_FILE_VERSION: u32 = 1;

/// On-disk client options, keyed by character id. The reference kept these
/// options across a relaunch in files below its per-character user directory
/// (docs/option-command-observations.json).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct OptionFile {
    pub version: u32,
    #[serde(default)]
    pub chars: HashMap<u32, SavedOptions>,
}

#[derive(Debug, Clone)]
pub struct OptionStore {
    path: PathBuf,
}

impl OptionStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("client-options.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn load_all(&self) -> Result<OptionFile> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(OptionFile {
                    version: OPTION_FILE_VERSION,
                    chars: HashMap::new(),
                });
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", self.path.display())),
        };
        let file: OptionFile = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse {}", self.path.display()))?;
        if file.version > OPTION_FILE_VERSION {
            return Err(anyhow!(
                "{} has client option schema version {}, this build understands up to {OPTION_FILE_VERSION}",
                self.path.display(),
                file.version,
            ));
        }
        Ok(file)
    }

    /// One character's options, `None` if the file or character is absent.
    pub fn load_for(&self, char_id: u32) -> Result<Option<SavedOptions>> {
        Ok(self.load_all()?.chars.remove(&char_id))
    }

    /// Writes every saved job master display flag into `record`, so the first
    /// login's zone-in burst has it before the character is identified.
    pub fn seed(&self, record: &JobMasteryRecordHandle) -> Result<()> {
        for (char_id, saved) in self.load_all()?.chars {
            if let Some(shown) = saved.job_mastery_display() {
                record.0.set(char_id, shown);
            }
        }
        Ok(())
    }

    /// Replaces one character's options and rewrites the file atomically.
    /// Refuses to write when the existing file cannot be read, so an
    /// unreadable file never costs another character their options.
    pub fn save_for(&self, char_id: u32, options: &SavedOptions) -> Result<()> {
        let mut all = self.load_all()?;
        all.version = OPTION_FILE_VERSION;
        all.chars.insert(char_id, options.clone());
        let bytes = serde_json::to_vec_pretty(&all).context("serialize client options")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionLoad {
    Idle,
    Loaded(u32),
    /// A failed load never saves, so a damaged file stays for inspection.
    Failed(u32),
}

#[derive(Resource, Debug, Clone)]
pub struct OptionStoreRes {
    pub store: Option<OptionStore>,
    pub loaded: OptionLoad,
    /// The options last loaded or written, so only real changes are saved.
    saved: Option<KeptOptions>,
    /// The character and options that the persistence member has still to write.
    pending: Option<(u32, KeptOptions)>,
}

impl OptionStoreRes {
    pub fn new(store: Option<OptionStore>) -> Self {
        Self {
            store,
            loaded: OptionLoad::Idle,
            saved: None,
            pending: None,
        }
    }
}

impl DeferredWrite for OptionStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, kept)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, &kept.to_saved()) {
            tracing::warn!(path = %store.path().display(), error = %e, "client options: save failed");
        }
    }
}

/// No config dir: the options stay session-only rather than persisting
/// somewhere volatile.
pub fn load_or_default() -> OptionStoreRes {
    match OptionStore::default_path() {
        Ok(path) => OptionStoreRes::new(Some(OptionStore::new(path))),
        Err(e) => {
            tracing::warn!(error = %e, "client options: no config dir; options will not persist");
            OptionStoreRes::new(None)
        }
    }
}

/// Restores the character's options on login or switch, then records them for writing
/// whenever a command or another owner of an option changes one.
pub fn sync_client_options(
    mut options: ResMut<ClientOptions>,
    mut consumers: OptionConsumers,
    mut res: ResMut<OptionStoreRes>,
) {
    let Some(id) = consumers.char_id() else {
        // Logged out: the next login, even of the same character, reloads
        // its options. The roster resets in-memory state such as the chat
        // timestamp, which the saved file still holds.
        res.loaded = OptionLoad::Idle;
        res.saved = None;
        return;
    };
    let current = match res.loaded {
        OptionLoad::Idle => None,
        OptionLoad::Loaded(c) | OptionLoad::Failed(c) => Some(c),
    };
    if current != Some(id) {
        let loaded = match &res.store {
            Some(store) => store.load_for(id).map_err(|e| (store.path().to_owned(), e)),
            None => Ok(None),
        };
        match loaded {
            Ok(saved) => {
                // A character without an entry starts from the first states,
                // not from the options of the character before it.
                consumers.restore(&mut options, &saved.unwrap_or_default());
                consumers.reset_login_state(&mut options);
                res.loaded = OptionLoad::Loaded(id);
                res.saved = Some(consumers.kept(&options));
            }
            Err((path, e)) => {
                tracing::warn!(path = %path.display(), error = %e, "client options: load failed");
                res.loaded = OptionLoad::Failed(id);
            }
        }
        return;
    }
    if res.loaded != OptionLoad::Loaded(id) {
        return;
    }
    let now = consumers.kept(&options);
    if res.saved == Some(now) {
        return;
    }
    res.saved = Some(now);
    res.pending = Some((id, now));
}

/// Loads client options per character from the host-side storage for the options
/// the reference kept. Omit its persistence member to keep changes session-only.
pub struct OptionStorePlugin;

impl Plugin for OptionStorePlugin {
    fn build(&self, app: &mut App) {
        let store = load_or_default();
        app.init_resource::<JobMasteryRecordHandle>();
        if let Some(file) = &store.store {
            if let Err(e) = file.seed(app.world().resource::<JobMasteryRecordHandle>()) {
                tracing::warn!(path = %file.path().display(), error = %e, "client options: load failed");
            }
        }
        app.insert_resource(store)
            .init_resource::<ClientOptions>()
            .add_systems(Update, sync_client_options.after(OptionCommandSet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deferred_write::StorePersistencePlugin;
    use crate::view_native::auto_target::AutoAttack;
    use crate::view_native::client_options::{
        OptionCommand, OptionCommandIssued, OptionCommandsPlugin, OptionRequest, Switch,
    };
    use bevy::prelude::*;
    use kuluu_render::hud::party_frame::PartyFrameSettings;
    use kuluu_render::nameplate_billboard::OverheadNames;
    use kuluu_render::snapshot::ChatTimestamp;
    use kuluu_render::SceneState;
    use kuluu_snapshot::SceneSnapshot;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "kuluu-client-options-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ))
    }

    fn app(path: PathBuf, char_id: u32) -> App {
        let mut app = loading_app(path, char_id);
        app.add_plugins(StorePersistencePlugin::<OptionStoreRes>::default());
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
        app.init_resource::<AutoAttack>()
            .init_resource::<OverheadNames>()
            .init_resource::<PartyFrameSettings>()
            .add_plugins(OptionCommandsPlugin)
            .insert_resource(OptionStoreRes::new(Some(OptionStore::new(path))))
            .add_systems(Update, sync_client_options.after(OptionCommandSet));
        app
    }

    fn send(app: &mut App, command: OptionCommand, line: &str) {
        app.world_mut()
            .write_message(OptionCommandIssued(OptionRequest {
                command,
                word: line.split_whitespace().nth(1).map(str::to_owned),
                line: line.to_owned(),
            }));
        app.update();
    }

    /// Sets one option of each kind away from its first state.
    fn change_options(app: &mut App) {
        send(
            app,
            OptionCommand::Switch(Switch::AutoTarget),
            "/autotarget off",
        );
        send(
            app,
            OptionCommand::Switch(Switch::IgnorePets),
            "/ignorepet on",
        );
        send(app, OptionCommand::Timestamp, "/timestamp");
        send(app, OptionCommand::SubtargetStep, "/groundtargetst 25");
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = OptionStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/client-options.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn a_relaunch_restores_the_kept_options_and_their_consumers() {
        let path = tmp_path();
        let mut first = app(path.clone(), 7);
        first.update();
        change_options(&mut first);

        let mut second = app(path.clone(), 7);
        second.update();
        let options = second.world().resource::<ClientOptions>();
        assert!(!options.get(Switch::AutoTarget));
        assert!(options.get(Switch::IgnorePets));
        assert_eq!(options.subtarget_step(), 25);
        assert!(!second.world().resource::<AutoAttack>().enabled);
        assert_eq!(
            second.world().resource::<SceneState>().chat_timestamp,
            ChatTimestamp::Minutes
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_relaunch_restores_the_party_tp_numeral_either_way() {
        let path = tmp_path();
        let shown = |app: &App| app.world().resource::<PartyFrameSettings>().show_tp;
        let mut first = app(path.clone(), 7);
        first.update();
        send(&mut first, OptionCommand::PartyInfo, "/partyinfo showtp on");
        let mut second = app(path.clone(), 7);
        second.update();
        assert!(shown(&second));
        send(
            &mut second,
            OptionCommand::PartyInfo,
            "/partyinfo showtp off",
        );
        let mut third = app(path.clone(), 7);
        third.update();
        assert!(!shown(&third));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_settings_file_without_the_party_tp_key_leaves_the_numeral_hidden() {
        let path = tmp_path();
        let store = OptionStore::new(path.clone());
        let mut saved = SavedOptions::default();
        saved.switches.insert("auto_target".to_owned(), false);
        store.save_for(7, &saved).unwrap();
        let mut app = app(path.clone(), 7);
        app.update();
        let frame = app.world().resource::<PartyFrameSettings>();
        assert!(!frame.show_tp);
        let options = app.world().resource::<ClientOptions>();
        assert!(!options.get(Switch::AutoTarget));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_relaunch_forgets_the_options_the_reference_did_not_keep() {
        let path = tmp_path();
        let mut first = app(path.clone(), 7);
        first.update();
        send(
            &mut first,
            OptionCommand::Switch(Switch::Names),
            "/names off",
        );
        send(
            &mut first,
            OptionCommand::Switch(Switch::BlockHelp),
            "/blockhelp on",
        );
        assert!(!first.world().resource::<OverheadNames>().shown);

        let mut second = app(path.clone(), 7);
        second.update();
        assert!(second.world().resource::<OverheadNames>().shown);
        assert!(!second
            .world()
            .resource::<ClientOptions>()
            .get(Switch::BlockHelp));
        std::fs::remove_file(&path).ok();
    }

    /// Logs the session out to the roster, then back in as `char_id`.
    fn relog(app: &mut App, char_id: u32) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = None;
        app.world_mut().resource_mut::<SceneState>().chat_timestamp = ChatTimestamp::Off;
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(char_id);
        app.update();
    }

    /// The reference kept timestamps through /logout and showed names again.
    #[test]
    fn a_relog_keeps_the_timestamp_and_shows_names_again() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.update();
        send(&mut app, OptionCommand::Timestamp, "/timestamp");
        let stamped = app.world().resource::<SceneState>().chat_timestamp;
        assert_ne!(stamped, ChatTimestamp::Off);
        send(&mut app, OptionCommand::Switch(Switch::Names), "/names off");
        assert!(!app.world().resource::<OverheadNames>().shown);

        relog(&mut app, 7);
        assert_eq!(app.world().resource::<SceneState>().chat_timestamp, stamped);
        assert!(app.world().resource::<OverheadNames>().shown);
        std::fs::remove_file(&path).ok();
    }

    /// A second character on the same install neither inherits hidden names
    /// nor the first character's timestamp.
    #[test]
    fn a_second_character_starts_with_names_and_its_own_timestamp() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.update();
        send(&mut app, OptionCommand::Timestamp, "/timestamp");
        send(&mut app, OptionCommand::Switch(Switch::Names), "/names off");

        relog(&mut app, 8);
        assert!(app.world().resource::<OverheadNames>().shown);
        assert_eq!(
            app.world().resource::<SceneState>().chat_timestamp,
            ChatTimestamp::Off
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn another_owner_of_an_option_saves_it_too() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.update();
        app.world_mut().resource_mut::<AutoAttack>().enabled = false;
        app.update();
        let saved = OptionStore::new(path.clone()).load_for(7).unwrap().unwrap();
        assert_eq!(saved.switches.get("auto_target"), Some(&false));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_character_without_saved_options_starts_from_the_first_states() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.update();
        change_options(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(9);
        app.update();
        assert_eq!(
            *app.world().resource::<ClientOptions>(),
            ClientOptions::default()
        );
        assert!(app.world().resource::<AutoAttack>().enabled);
        app.update();
        let store = OptionStore::new(path.clone());
        assert_eq!(
            store.load_for(7).unwrap().unwrap().subtarget_step,
            Some(25),
            "a switch keeps the other character's options"
        );
        assert!(
            store.load_for(9).unwrap().is_none(),
            "a switch saves nothing"
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_saved_job_master_display_flag_is_recorded_before_any_character_is_known() {
        let path = tmp_path();
        let mut app = app(path.clone(), 7);
        app.update();
        send(
            &mut app,
            OptionCommand::Switch(Switch::JobMasteryDisplay),
            "/jobmasterdisp off",
        );
        let record = JobMasteryRecordHandle::default();
        OptionStore::new(path.clone()).seed(&record).unwrap();
        assert!(!record.0.shown(7));
        assert!(record.0.shown(8));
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
            app.world().resource::<OptionStoreRes>().loaded,
            OptionLoad::Failed(7)
        );
        change_options(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), corrupt);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_saved_increment_outside_the_range_is_clamped() {
        let path = tmp_path();
        std::fs::write(
            &path,
            r#"{"version":1,"chars":{"7":{"subtarget_step":900}}}"#,
        )
        .unwrap();
        let mut app = app(path.clone(), 7);
        app.update();
        assert_eq!(
            app.world().resource::<ClientOptions>().subtarget_step(),
            100
        );
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn future_schema_version_is_a_load_error() {
        let store = OptionStore::new(tmp_path());
        let future = OPTION_FILE_VERSION + 1;
        std::fs::write(
            store.path(),
            format!(r#"{{"version":{future},"chars":{{}}}}"#),
        )
        .unwrap();
        assert!(store.load_for(7).is_err());
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn without_the_persistence_member_a_changed_option_writes_nothing() {
        let path = tmp_path();
        let mut app = loading_app(path.clone(), 7);
        app.update();
        change_options(&mut app);
        assert!(!path.exists());
    }
}
