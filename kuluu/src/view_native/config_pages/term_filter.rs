use std::io;
use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{
    ConfigFieldEdited, ConfigFieldValues, ConfigKey, DisabledConfigRows,
};
use kuluu_render::snapshot::SceneState;
use kuluu_render::term_filter::{TermFilterMode, TermFilterRules};

use super::ConfigStoreRes;

pub(super) const TERM_FILTER: ConfigKey = ConfigKey::new("term_filter");

const ENABLED: u16 = 0;
const DISPLAY_NAME_ONLY: u16 = 1;
const DISABLED: u16 = 2;

/// The reference prints the missing-list lines in log mode 123
/// (docs/two-client-party-filter-paired-observations-20261128.json, term-filter).
const MISSING_LIST_LOG_MODE: u8 = 123;

/// The reference draws the Term Filter row disabled for about 2.5 s after any
/// Enter on it, a refused On or an Off included (dim through 2.36 s, normal by
/// 2.74 s; docs/config-misc4-term-filter-dim-observations-20261220.json).
const ROW_REST: Duration = Duration::from_millis(2500);

const MISSING_LIST_LINES: [&str; 2] = [
    "Unable to find prohibited.txt.",
    " Create \\ffxiuser in prohibited.txt to activate the Term Filter.",
];

const MISSING_ALLOWED_LINES: [&str; 2] = [
    "Unable to find allowed.txt.",
    " Create \\ffxiuser in allowed.txt to activate the Term Filter.",
];

/// The two list files. `allowed.txt` sits beside `prohibited.txt`.
#[derive(Resource, Debug, Clone)]
struct TermFilterList {
    path: Option<PathBuf>,
    contents: Option<(Vec<u8>, Vec<u8>)>,
}

/// Which list file a load failed on.
struct MissingList {
    allowed: bool,
    error: io::Error,
}

impl TermFilterList {
    fn from_path(path: Option<PathBuf>) -> Self {
        Self {
            path,
            contents: None,
        }
    }

    fn load(&mut self) -> Result<(), MissingList> {
        self.contents = None;
        let Some(path) = self.path.as_ref() else {
            return Err(MissingList {
                allowed: false,
                error: io::Error::new(
                    io::ErrorKind::NotFound,
                    "Kuluu Term Filter path is unavailable",
                ),
            });
        };
        let prohibited = std::fs::read(path).map_err(|error| MissingList {
            allowed: false,
            error,
        })?;
        let allowed =
            std::fs::read(path.with_file_name("allowed.txt")).map_err(|error| MissingList {
                allowed: true,
                error,
            })?;
        self.contents = Some((prohibited, allowed));
        Ok(())
    }

    fn rules(&self, mode: TermFilterMode) -> TermFilterRules {
        match &self.contents {
            Some((prohibited, allowed)) => TermFilterRules::new(mode, prohibited, allowed),
            None => TermFilterRules::default(),
        }
    }
}

pub(super) struct TermFilterPlugin {
    path: Option<PathBuf>,
}

impl Default for TermFilterPlugin {
    fn default() -> Self {
        Self {
            path: kuluu_session::config_dir::config_file("ffxiuser/prohibited.txt").ok(),
        }
    }
}

impl TermFilterPlugin {
    #[cfg(test)]
    pub(super) fn at_path(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }
}

impl Plugin for TermFilterPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TermFilterList::from_path(self.path.clone()))
            .init_resource::<TermFilterRules>()
            .init_resource::<DisabledConfigRows>()
            .add_systems(
                Update,
                (
                    apply_term_filter_edits
                        .after(super::sync_config_store)
                        .before(super::publish_config_values),
                    rest_row_after_edits,
                    reload_on_session_end,
                ),
            );
    }
}

fn mode_of(value: u16) -> TermFilterMode {
    match value {
        ENABLED => TermFilterMode::On,
        DISPLAY_NAME_ONLY => TermFilterMode::DisplayNameOnly,
        _ => TermFilterMode::Off,
    }
}

fn apply_term_filter_edits(
    mut edits: MessageReader<ConfigFieldEdited>,
    mut list: ResMut<TermFilterList>,
    mut rules: ResMut<TermFilterRules>,
    mut store: ResMut<ConfigStoreRes>,
    mut values: ResMut<ConfigFieldValues>,
    mut scene: ResMut<SceneState>,
) {
    for edit in edits.read().filter(|edit| edit.key == TERM_FILTER) {
        let mut value = if edit.value == ENABLED || edit.value == DISPLAY_NAME_ONLY {
            edit.value
        } else {
            DISABLED
        };
        if value == DISABLED {
            list.contents = None;
        } else if let Err(missing) = list.load() {
            // On and Display Name Only both need the lists; without them the
            // reference keeps Off.
            value = DISABLED;
            if missing.error.kind() != io::ErrorKind::NotFound {
                tracing::warn!(
                    path = ?list.path,
                    error = %missing.error,
                    "Term Filter: could not read a list"
                );
            } else {
                let lines = if missing.allowed {
                    MISSING_ALLOWED_LINES
                } else {
                    MISSING_LIST_LINES
                };
                for line in lines {
                    scene.push_local_toast(kuluu_snapshot::ChatLine {
                        channel: kuluu_snapshot::ChatChannel::GameMessage {
                            log_mode: Some(MISSING_LIST_LOG_MODE),
                        },
                        text: line.to_owned(),
                        ..Default::default()
                    });
                }
            }
        }
        *rules = list.rules(mode_of(value));
        store.values.insert(TERM_FILTER, value);
        values.set(TERM_FILTER, value);
    }
}

/// Draws the row disabled for [`ROW_REST`] after each Enter on it. The clock
/// keeps running while the page is closed, as in the reference.
fn rest_row_after_edits(
    mut edits: MessageReader<ConfigFieldEdited>,
    time: Res<Time<Real>>,
    mut until: Local<Option<Duration>>,
    mut rows: ResMut<DisabledConfigRows>,
) {
    let now = time.elapsed();
    if edits.read().any(|edit| edit.key == TERM_FILTER) {
        *until = Some(now + ROW_REST);
    }
    let resting = until.is_some_and(|until| now < until);
    if !resting {
        *until = None;
    }
    if rows.contains(TERM_FILTER) != resting {
        rows.set(TERM_FILTER, resting);
    }
}

/// Reads the lists again when the session ends, so the next session sees
/// edits made to the files in between.
fn reload_on_session_end(
    scene: Res<SceneState>,
    mut was_in_world: Local<bool>,
    values: Res<ConfigFieldValues>,
    mut list: ResMut<TermFilterList>,
    mut rules: ResMut<TermFilterRules>,
) {
    let in_world = scene.snapshot.self_char_id.is_some();
    if *was_in_world && !in_world {
        let mode = mode_of(values.get(TERM_FILTER));
        if mode != TermFilterMode::Off && list.load().is_err() {
            *rules = TermFilterRules::default();
            return;
        }
        *rules = list.rules(mode);
    }
    *was_in_world = in_world;
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn test_app(path: PathBuf) -> App {
        let mut app = App::new();
        app.add_message::<ConfigFieldEdited>()
            .insert_resource(ConfigStoreRes::new(None))
            .init_resource::<ConfigFieldValues>()
            .insert_resource(SceneState::default())
            .init_resource::<Time<Real>>()
            .add_plugins(TermFilterPlugin::at_path(path));
        // The real clock counts from its first update.
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::ZERO);
        app
    }

    fn advance(app: &mut App, by: Duration) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(by);
        app.update();
    }

    fn row_disabled(app: &App) -> bool {
        app.world()
            .resource::<DisabledConfigRows>()
            .contains(TERM_FILTER)
    }

    fn choose(app: &mut App, value: u16) {
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(TERM_FILTER, value);
        app.world_mut()
            .resource_mut::<Messages<ConfigFieldEdited>>()
            .write(ConfigFieldEdited {
                key: TERM_FILTER,
                value,
            });
        app.update();
    }

    #[test]
    fn enabling_without_a_list_stays_off_and_prints_both_reference_lines() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        let mut app = test_app(path);

        choose(&mut app, ENABLED);

        let store = app.world().resource::<ConfigStoreRes>();
        assert_eq!(store.values.get(&TERM_FILTER), Some(&DISABLED));
        assert_eq!(
            app.world().resource::<ConfigFieldValues>().get(TERM_FILTER),
            DISABLED
        );
        let scene = app.world().resource::<SceneState>();
        assert_eq!(scene.local_toasts.len(), 2);
        assert_eq!(scene.local_toasts[0].text, MISSING_LIST_LINES[0]);
        assert_eq!(scene.local_toasts[1].text, MISSING_LIST_LINES[1]);
        assert!(scene.local_toasts.iter().all(|line| line.channel
            == kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(MISSING_LIST_LOG_MODE)
            }));
    }

    #[test]
    fn display_name_only_without_a_list_is_refused_like_on() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        let mut app = test_app(path);

        choose(&mut app, DISPLAY_NAME_ONLY);

        assert_eq!(
            app.world().resource::<ConfigFieldValues>().get(TERM_FILTER),
            DISABLED
        );
        let scene = app.world().resource::<SceneState>();
        let texts: Vec<_> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, MISSING_LIST_LINES);
    }

    #[test]
    fn every_enter_on_the_row_disables_it_for_the_rest_time() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        let mut app = test_app(path);
        app.update();
        assert!(!row_disabled(&app));

        // Off is already applied and prints nothing, yet the row still rests.
        choose(&mut app, DISABLED);
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert!(row_disabled(&app));
        advance(&mut app, Duration::from_millis(2400));
        assert!(row_disabled(&app));
        advance(&mut app, Duration::from_millis(200));
        assert!(!row_disabled(&app));

        // An Enter during the rest starts it again.
        choose(&mut app, ENABLED);
        advance(&mut app, Duration::from_millis(2000));
        choose(&mut app, DISPLAY_NAME_ONLY);
        advance(&mut app, Duration::from_millis(2000));
        assert!(row_disabled(&app));
        advance(&mut app, Duration::from_millis(600));
        assert!(!row_disabled(&app));
    }

    fn write_lists(path: &std::path::Path, allowed: Option<&[u8]>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"sample terms\n").unwrap();
        if let Some(allowed) = allowed {
            std::fs::write(path.with_file_name("allowed.txt"), allowed).unwrap();
        }
    }

    fn shout(text: &str) -> kuluu_snapshot::ChatLine {
        kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::Shout,
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn enabling_with_both_lists_stores_on_and_filters() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        write_lists(&path, Some(b"sample terms ok\n"));
        let mut app = test_app(path);

        choose(&mut app, ENABLED);

        let store = app.world().resource::<ConfigStoreRes>();
        assert_eq!(store.values.get(&TERM_FILTER), Some(&ENABLED));
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        let rules = app.world().resource::<TermFilterRules>();
        assert_eq!(rules.mode, TermFilterMode::On);
        assert_eq!(
            rules.verdict(&shout("a sample terms b")),
            kuluu_render::term_filter::TermVerdict::Drop
        );
        assert_eq!(
            rules.verdict(&shout("a sample terms ok b")),
            kuluu_render::term_filter::TermVerdict::Keep
        );
    }

    #[test]
    fn enabling_without_allowed_txt_stays_off_and_prints_its_own_line() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        write_lists(&path, None);
        let mut app = test_app(path);

        choose(&mut app, ENABLED);

        let store = app.world().resource::<ConfigStoreRes>();
        assert_eq!(store.values.get(&TERM_FILTER), Some(&DISABLED));
        let scene = app.world().resource::<SceneState>();
        assert_eq!(scene.local_toasts.len(), 2);
        assert_eq!(scene.local_toasts[0].text, MISSING_ALLOWED_LINES[0]);
        assert_eq!(scene.local_toasts[1].text, MISSING_ALLOWED_LINES[1]);
        assert_eq!(
            app.world().resource::<TermFilterRules>().mode,
            TermFilterMode::Off
        );
    }

    #[test]
    fn display_name_only_loads_the_lists_silently_and_off_clears_them() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        write_lists(&path, Some(b"x\n"));
        let mut app = test_app(path);

        choose(&mut app, DISPLAY_NAME_ONLY);
        assert_eq!(
            app.world().resource::<TermFilterRules>().mode,
            TermFilterMode::DisplayNameOnly
        );
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());

        choose(&mut app, DISABLED);
        assert_eq!(
            app.world().resource::<TermFilterRules>().mode,
            TermFilterMode::Off
        );
    }

    #[test]
    fn default_list_path_is_owned_by_kuluu() {
        let path = TermFilterPlugin::default().path.unwrap();
        assert!(path.ends_with("kuluu/ffxiuser/prohibited.txt"));
    }
}
