use std::io;
use std::path::PathBuf;

use bevy::prelude::*;
use kuluu_render::hud::config_page::{ConfigFieldEdited, ConfigFieldValues, ConfigKey};
use kuluu_render::snapshot::{system_chat_line, SceneState};

use super::ConfigStoreRes;

pub(super) const TERM_FILTER: ConfigKey = ConfigKey::new("term_filter");

const ENABLED: u16 = 0;
const DISPLAY_NAME_ONLY: u16 = 1;
const DISABLED: u16 = 2;

const MISSING_LIST_LINES: [&str; 2] = [
    "Unable to find prohibited.txt.",
    " Create \\ffxiuser in prohibited.txt to activate the Term Filter.",
];

#[derive(Resource, Debug, Clone)]
struct TermFilterList {
    path: Option<PathBuf>,
    /// The activation gate retains bytes only; the file format and matching policy
    /// remain separate from this missing-file behavior.
    contents: Option<Vec<u8>>,
}

impl TermFilterList {
    fn from_path(path: Option<PathBuf>) -> Self {
        Self {
            path,
            contents: None,
        }
    }

    fn load(&mut self) -> io::Result<()> {
        let Some(path) = self.path.as_ref() else {
            self.contents = None;
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Kuluu Term Filter path is unavailable",
            ));
        };

        match std::fs::read(path) {
            Ok(contents) => {
                self.contents = Some(contents);
                Ok(())
            }
            Err(error) => {
                self.contents = None;
                Err(error)
            }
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
    fn at_path(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }
}

impl Plugin for TermFilterPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TermFilterList::from_path(self.path.clone()))
            .add_systems(
                Update,
                apply_term_filter_edits
                    .after(super::sync_config_store)
                    .before(super::publish_config_values),
            );
    }
}

fn apply_term_filter_edits(
    mut edits: MessageReader<ConfigFieldEdited>,
    mut list: ResMut<TermFilterList>,
    mut store: ResMut<ConfigStoreRes>,
    mut values: ResMut<ConfigFieldValues>,
    mut scene: ResMut<SceneState>,
) {
    for edit in edits.read().filter(|edit| edit.key == TERM_FILTER) {
        if edit.value == ENABLED {
            match list.load() {
                Ok(()) => {
                    store.values.insert(TERM_FILTER, ENABLED);
                    values.set(TERM_FILTER, ENABLED);
                }
                Err(error) => {
                    store.values.insert(TERM_FILTER, DISABLED);
                    values.set(TERM_FILTER, DISABLED);
                    if error.kind() == io::ErrorKind::NotFound {
                        for line in MISSING_LIST_LINES {
                            scene.push_local_toast(system_chat_line(line.to_owned()));
                        }
                    } else {
                        tracing::warn!(
                            path = ?list.path,
                            error = %error,
                            "Term Filter: could not read prohibited.txt"
                        );
                    }
                }
            }
        } else {
            if edit.value == DISABLED {
                list.contents = None;
            }
            let value = if edit.value == DISPLAY_NAME_ONLY {
                DISPLAY_NAME_ONLY
            } else {
                DISABLED
            };
            store.values.insert(TERM_FILTER, value);
            values.set(TERM_FILTER, value);
        }
    }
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
            .add_plugins(TermFilterPlugin::at_path(path));
        app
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
        assert!(scene
            .local_toasts
            .iter()
            .all(|line| format!("{:?}", line.channel) == "System"));
    }

    #[test]
    fn enabling_with_a_list_stores_on_and_keeps_the_contents_opaque() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("ffxiuser").join("prohibited.txt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"sample terms\n").unwrap();
        let mut app = test_app(path.clone());

        choose(&mut app, ENABLED);

        let store = app.world().resource::<ConfigStoreRes>();
        assert_eq!(store.values.get(&TERM_FILTER), Some(&ENABLED));
        assert_eq!(
            app.world().resource::<ConfigFieldValues>().get(TERM_FILTER),
            ENABLED
        );
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert_eq!(
            app.world().resource::<TermFilterList>().contents.as_deref(),
            Some(&b"sample terms\n"[..])
        );
    }

    #[test]
    fn default_list_path_is_owned_by_kuluu() {
        let path = TermFilterPlugin::default().path.unwrap();
        assert!(path.ends_with("kuluu/ffxiuser/prohibited.txt"));
    }
}
