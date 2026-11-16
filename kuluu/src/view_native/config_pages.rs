//! Config pages on the host: page input, the binding of each field to the
//! plugin that consumes it, and the store for fields that no plugin owns yet.
//!
//! `hud::config_page` draws the page and holds its cursor model. This plugin
//! claims the keys while a page is open, so the shared menu input never sees
//! them. Each edit goes to the field's owner:
//!
//! | Field | Owner |
//! | --- | --- |
//! | Auto-target during battle | [`ClientOptions`] through [`OptionSwitchSet`] |
//! | Sound Effects Volume, Music Volume | [`AudioMuteState`] (`audio.json`) |
//! | Windows > Timestamp | `SceneState::chat_timestamp`, shared with `/timestamp` |
//! | Gamma R, G, B; Inventory Sort and Type | [`ConfigStore`], per character |
//!
//! The stored fields show, edit and persist, but nothing consumes them yet
//! (kuluu-next-vxne.5). Omitting this plugin leaves the Config category rows
//! inert.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::audio::AudioMuteState;
use kuluu_render::hud::config_page::{
    open_page, ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageCursors,
    ConfigPagePresenterPlugin, ConfigPagePresenterSet, PageKey, PageOutcome,
};
use kuluu_render::hud::config_submenu::CHAT_TIMESTAMP;
use kuluu_render::input_mode::InputMode;
use kuluu_render::snapshot::SceneState;
use kuluu_render::{Action, Bindings};

use crate::config_store::ConfigStore;

use super::client_options::{ClientOptions, OptionConsumers, OptionSwitchSet, Switch};
use super::config_submenus::{timestamp_from_value, timestamp_value};
use super::input::handle_input_system;
use super::text_input::{text_input_system, KeyEventStreams, WorldKeyClaims};
use super::{AppPhase, DatRootRes};

/// Volume sliders have 100 levels; the gain is the level over 100.
const VOLUME_LEVELS: f32 = 100.0;

pub struct ConfigPagesPlugin;

impl Plugin for ConfigPagesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ConfigPagePresenterPlugin::new(OnEnter(AppPhase::InGame)))
            .add_message::<ConfigFieldEdited>()
            .add_message::<OptionSwitchSet>()
            .init_resource::<ClientOptions>()
            .init_resource::<AudioMuteState>()
            .insert_resource(ConfigStoreRes::load_or_default())
            .add_systems(
                Update,
                load_config_text.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    config_page_input_system
                        .after(handle_input_system)
                        .before(text_input_system),
                    apply_config_edits,
                    sync_config_store,
                    publish_config_values,
                )
                    .chain()
                    .before(ConfigPagePresenterSet)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// Re-reads the help table whenever the launcher swaps the install.
fn load_config_text(
    root: Res<DatRootRes>,
    mut text: ResMut<kuluu_render::hud::config_page::ConfigPageText>,
) {
    text.help = match root.get() {
        Some(root) => {
            ffxi_dat::MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_HELP_FILE_ID)
        }
        None => ffxi_dat::MenuTextTable::default(),
    };
}

pub(super) fn page_key(bindings: &Bindings, key: &bevy::input::keyboard::Key) -> Option<PageKey> {
    [
        (Action::NavUp, PageKey::Up),
        (Action::NavDown, PageKey::Down),
        (Action::NavLeft, PageKey::Left),
        (Action::NavRight, PageKey::Right),
        (Action::NavConfirm, PageKey::Confirm),
        (Action::NavCancel, PageKey::Cancel),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, page_key)| page_key)
}

/// Delay before a held Left or Right repeats on a grabbed slider, and the gap
/// between repeats. Fitted to the reference: holding Left stepped about 12
/// levels in 1 s and 41 levels in 3 s.
const HOLD_DELAY: Duration = Duration::from_millis(240);
const HOLD_INTERVAL: Duration = Duration::from_millis(69);

/// The held key that steps a grabbed slider.
#[derive(Debug, Clone, Copy)]
struct SliderHold {
    key_code: KeyCode,
    page_key: PageKey,
    next: Duration,
}

/// The page state one key press reads and writes.
#[derive(SystemParam)]
struct PageInput<'w> {
    mode: ResMut<'w, InputMode>,
    cursors: ResMut<'w, ConfigPageCursors>,
    values: ResMut<'w, ConfigFieldValues>,
}

impl PageInput<'_> {
    fn grabbed(&self) -> bool {
        open_page(&self.mode).is_some_and(|page| self.cursors.get(page).grabbed)
    }

    fn press(&mut self, key: PageKey, edits: &mut MessageWriter<ConfigFieldEdited>) {
        let Some(page) = open_page(&self.mode) else {
            return;
        };
        match self
            .cursors
            .get_mut(page)
            .press(page.page(), &self.values, key)
        {
            PageOutcome::Stay => {}
            PageOutcome::Edit(edit) => {
                // Later keys this frame see the new level.
                self.values.set(edit.key, edit.value);
                edits.write(edit);
            }
            PageOutcome::Close => {
                if let InputMode::Menu(stack) = &mut *self.mode {
                    stack.pop();
                }
            }
        }
    }
}

/// Owns every key while a page is open. A held Left or Right steps a grabbed
/// slider at the reference rate rather than the system's key repeat rate;
/// other held keys repeat at the system rate, as in other menus.
fn config_page_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    held: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut page: PageInput,
    mut claims: ResMut<WorldKeyClaims>,
    mut edits: MessageWriter<ConfigFieldEdited>,
    mut hold: Local<Option<SliderHold>>,
) {
    let now = time.elapsed();
    let pad: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let presses: Vec<_> = events
        .keyboard
        .read()
        .chain(pad.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| (ev.logical_key.clone(), ev.key_code, ev.repeat))
        .collect();
    for (key, key_code, repeat) in presses {
        if open_page(&page.mode).is_none() {
            *hold = None;
            return;
        }
        claims.claim(&key);
        let Some(page_key) = page_key(&bindings, &key) else {
            continue;
        };
        let step = page.grabbed() && matches!(page_key, PageKey::Left | PageKey::Right);
        if step && repeat {
            continue;
        }
        page.press(page_key, &mut edits);
        if step {
            *hold = Some(SliderHold {
                key_code,
                page_key,
                next: now + HOLD_DELAY,
            });
        }
    }
    let Some(mut current) = *hold else {
        return;
    };
    if !held.pressed(current.key_code) || !page.grabbed() {
        *hold = None;
        return;
    }
    while now >= current.next {
        page.press(current.page_key, &mut edits);
        current.next += HOLD_INTERVAL;
    }
    *hold = Some(current);
}

pub(super) fn apply_config_edits(
    mut edits: MessageReader<ConfigFieldEdited>,
    mut switches: MessageWriter<OptionSwitchSet>,
    mut audio: ResMut<AudioMuteState>,
    mut store: ResMut<ConfigStoreRes>,
    mut scene: ResMut<SceneState>,
) {
    for edit in edits.read() {
        match edit.key {
            ConfigKey::AUTO_TARGET => {
                switches.write(OptionSwitchSet {
                    switch: Switch::AutoTarget,
                    value: edit.value != 0,
                });
            }
            ConfigKey::EFFECTS_VOLUME => audio.effects = f32::from(edit.value) / VOLUME_LEVELS,
            ConfigKey::MUSIC_VOLUME => audio.music = f32::from(edit.value) / VOLUME_LEVELS,
            CHAT_TIMESTAMP => scene.chat_timestamp = timestamp_from_value(edit.value),
            key => {
                store.values.insert(key, edit.value);
            }
        }
    }
}

/// Writes every key's current value from its owner, before the page draws.
pub(super) fn publish_config_values(
    options: Res<ClientOptions>,
    // These read the audio and scene state: the switch consumers hold them
    // mutably.
    mut owners: ParamSet<(OptionConsumers, Res<AudioMuteState>, Res<SceneState>)>,
    store: Res<ConfigStoreRes>,
    mut values: ResMut<ConfigFieldValues>,
) {
    let level = |gain: f32| (gain.clamp(0.0, 1.0) * VOLUME_LEVELS).round() as u16;
    let auto_target = owners.p0().switch(&options, Switch::AutoTarget);
    let (effects, music) = {
        let audio = owners.p1();
        (audio.effects, audio.music)
    };
    let timestamp = owners.p2().chat_timestamp;
    for key in ConfigKey::all() {
        let value = match key {
            ConfigKey::AUTO_TARGET => u16::from(auto_target),
            ConfigKey::EFFECTS_VOLUME => level(effects),
            ConfigKey::MUSIC_VOLUME => level(music),
            CHAT_TIMESTAMP => timestamp_value(timestamp),
            key => store.values.get(&key).copied().unwrap_or(key.initial()),
        };
        if values.get(key) != value {
            values.set(key, value);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoreLoad {
    Idle,
    Loaded(u32),
    /// A failed load never saves, so a damaged file stays for inspection.
    Failed(u32),
}

#[derive(Resource, Debug, Clone)]
pub struct ConfigStoreRes {
    store: Option<ConfigStore>,
    loaded: StoreLoad,
    /// The current character's stored values.
    values: BTreeMap<ConfigKey, u16>,
    saved: BTreeMap<ConfigKey, u16>,
}

impl ConfigStoreRes {
    pub fn new(store: Option<ConfigStore>) -> Self {
        Self {
            store,
            loaded: StoreLoad::Idle,
            values: BTreeMap::new(),
            saved: BTreeMap::new(),
        }
    }

    /// No config dir: the values stay session-only.
    fn load_or_default() -> Self {
        match ConfigStore::default_path() {
            Ok(path) => Self::new(Some(ConfigStore::new(path))),
            Err(e) => {
                tracing::warn!(error = %e, "Config: no config dir; values will not persist");
                Self::new(None)
            }
        }
    }
}

/// Loads the character's values on login or switch, then saves each change.
pub(super) fn sync_config_store(scene: Res<SceneState>, mut res: ResMut<ConfigStoreRes>) {
    let Some(id) = scene.snapshot.self_char_id else {
        return;
    };
    let current = match res.loaded {
        StoreLoad::Idle => None,
        StoreLoad::Loaded(c) | StoreLoad::Failed(c) => Some(c),
    };
    if current != Some(id) {
        let loaded = match &res.store {
            Some(store) => store.load_for(id).map_err(|e| (store.path().to_owned(), e)),
            None => Ok(BTreeMap::new()),
        };
        match loaded {
            Ok(values) => {
                // A character without an entry starts from the initial
                // values, not from the character before it.
                res.saved = values.clone();
                res.values = values;
                res.loaded = StoreLoad::Loaded(id);
            }
            Err((path, e)) => {
                tracing::warn!(path = %path.display(), error = %e, "Config: load failed");
                res.values.clear();
                res.loaded = StoreLoad::Failed(id);
            }
        }
        return;
    }
    if res.loaded != StoreLoad::Loaded(id) || res.values == res.saved {
        return;
    }
    res.saved = res.values.clone();
    let Some(store) = res.store.clone() else {
        return;
    };
    if let Err(e) = store.save_for(id, &res.values) {
        tracing::warn!(path = %store.path().display(), error = %e, "Config: save failed");
    }
}

#[cfg(test)]
mod tests;
