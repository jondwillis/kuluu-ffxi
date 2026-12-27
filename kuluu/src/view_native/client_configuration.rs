//! The one owner of the client's setting files at startup: what is loaded, when, and which
//! domain writes its file back.
//!
//! The graphics file is loaded ahead of the window, which opens in the saved mode
//! ([`LoadedGraphics`]). Every other domain loads when [`ClientConfigurationPlugins`] joins the
//! app. The stores own their paths, formats and defaults, and keep a damaged file aside as
//! `<name>.damaged`. Disable a `*PersistencePlugin` member to run a domain read-only.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use kuluu_render::audio::AudioMuteState;
use kuluu_render::camera_preferences::CameraPreferences;
use kuluu_render::hud_settings::ChatLayout;
use kuluu_render::{Bindings, GraphicsSettings, HudSettings, InputFeedbackSettings, PadBindings};

use crate::audio_store::{AudioStateRes, AudioStore};
use crate::graphics_store::{GraphicsStateRes, GraphicsStore, StoredSettings};
use crate::keybinds_store::{KeybindsStateRes, KeybindsStore, PersistedKeybinds};
use crate::padbinds_store::{PadBindsStore, PadBindsStoreRes};
use crate::platform::PlatformProfile;

/// The saved graphics settings, loaded before the window exists. As a plugin it publishes them
/// with the store that writes them back.
#[derive(Clone)]
pub(super) struct LoadedGraphics {
    pub(super) settings: GraphicsSettings,
    store: GraphicsStore,
    preserved_chat_layout: Option<ChatLayout>,
    stored_camera: CameraPreferences,
    feedback: InputFeedbackSettings,
    hud: HudSettings,
}

impl LoadedGraphics {
    pub(super) fn load(profile: &PlatformProfile, baseline: bool) -> Self {
        let (stored, store) = crate::graphics_store::load_or_default();
        Self::prepare(stored, store, profile, baseline)
    }

    /// Applies the host's first-run defaults and the baseline chat layout to loaded settings.
    fn prepare(
        stored: StoredSettings,
        store: GraphicsStore,
        profile: &PlatformProfile,
        baseline: bool,
    ) -> Self {
        let StoredSettings {
            graphics: mut settings,
            camera: stored_camera,
            feedback,
            mut hud,
        } = stored;
        crate::platform::defaults::apply_form_factor_defaults(
            profile,
            store.path().exists(),
            &mut settings,
        );
        let preserved_chat_layout = baseline
            .then(|| crate::graphics_store::hide_enhanced_chat_layout(&mut hud.chat_layout))
            .flatten();
        Self {
            settings,
            store,
            preserved_chat_layout,
            stored_camera,
            feedback,
            hud,
        }
    }
}

impl Plugin for LoadedGraphics {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.settings.clone())
            .insert_resource(self.feedback.clone())
            .insert_resource(self.hud.clone())
            .insert_resource(GraphicsStateRes {
                store: self.store.clone(),
                preserved_chat_layout: self.preserved_chat_layout,
                stored_camera: self.stored_camera.clone(),
            });
    }
}

pub(super) struct GraphicsPersistencePlugin;

impl Plugin for GraphicsPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            crate::graphics_store::persist_graphics_on_change
                .run_if(resource_exists::<GraphicsStateRes>),
        );
    }
}

#[derive(Clone)]
struct AudioConfigurationPlugin {
    state: AudioMuteState,
    store: AudioStore,
}

impl AudioConfigurationPlugin {
    fn new(saved: AudioMuteState, store: AudioStore, mute: bool) -> Self {
        // `--mute` wins over the file for both categories; the saved master volume stays.
        let state = if mute {
            AudioMuteState {
                bgm: true,
                sfx: true,
                ..saved
            }
        } else {
            saved
        };
        Self { state, store }
    }
}

impl Plugin for AudioConfigurationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.state)
            .insert_resource(AudioStateRes {
                store: self.store.clone(),
            });
    }
}

pub(super) struct AudioPersistencePlugin;

impl Plugin for AudioPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            crate::audio_store::persist_audio_on_change.run_if(resource_exists::<AudioStateRes>),
        );
    }
}

#[derive(Clone)]
struct KeybindsConfigurationPlugin {
    bindings: Bindings,
    persisted: PersistedKeybinds,
    store: KeybindsStore,
}

impl KeybindsConfigurationPlugin {
    fn load() -> Self {
        let (bindings, persisted) = crate::keybinds_store::load_or_default();
        let store = KeybindsStore::new(
            KeybindsStore::default_path()
                .unwrap_or_else(|_| std::env::temp_dir().join("ffxi-keybinds.json")),
        );
        Self {
            bindings,
            persisted,
            store,
        }
    }
}

impl Plugin for KeybindsConfigurationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.bindings.clone())
            .insert_resource(KeybindsStateRes {
                store: self.store.clone(),
                persisted: self.persisted.clone(),
            });
    }
}

pub(super) struct KeybindsPersistencePlugin;

impl Plugin for KeybindsPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            crate::keybinds_store::persist_keybinds_on_change
                .run_if(resource_exists::<KeybindsStateRes>),
        );
    }
}

struct PadBindsConfigurationPlugin {
    bindings: PadBindings,
    store: PadBindsStore,
}

impl PadBindsConfigurationPlugin {
    fn load() -> Self {
        let (bindings, store) = crate::padbinds_store::load_or_default();
        Self { bindings, store }
    }
}

impl Plugin for PadBindsConfigurationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.bindings.clone())
            .insert_resource(PadBindsStoreRes(self.store.clone()));
    }
}

pub(super) struct PadBindsPersistencePlugin;

impl Plugin for PadBindsPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            crate::padbinds_store::persist_padbinds_on_change
                .run_if(resource_exists::<PadBindsStoreRes>),
        );
    }
}

/// The registry of installed DAT overlays, when the host has a config directory.
struct OverlayRegistryPlugin;

impl Plugin for OverlayRegistryPlugin {
    fn build(&self, app: &mut App) {
        if let Some(store) = crate::overlay_store::default_store() {
            app.insert_resource(crate::overlay_store::OverlayStoreRes { store });
        }
    }
}

/// Every setting domain of the native client. Launcher settings and credentials stay with the
/// launcher.
pub(super) struct ClientConfigurationPlugins {
    graphics: LoadedGraphics,
    audio: AudioConfigurationPlugin,
    keybinds: KeybindsConfigurationPlugin,
    pad: PadBindsConfigurationPlugin,
}

impl ClientConfigurationPlugins {
    pub(super) fn load(graphics: LoadedGraphics, mute: bool) -> Self {
        let (audio, audio_store) = crate::audio_store::load_or_default();
        Self {
            graphics,
            audio: AudioConfigurationPlugin::new(audio, audio_store, mute),
            keybinds: KeybindsConfigurationPlugin::load(),
            pad: PadBindsConfigurationPlugin::load(),
        }
    }
}

impl PluginGroup for ClientConfigurationPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(self.graphics)
            .add(GraphicsPersistencePlugin)
            .add(self.audio)
            .add(AudioPersistencePlugin)
            .add(self.keybinds)
            .add(KeybindsPersistencePlugin)
            .add(self.pad)
            .add(PadBindsPersistencePlugin)
            .add(OverlayRegistryPlugin)
            .add(crate::marker_store::MarkerStorePlugin)
            .add(crate::item_order_store::ItemOrderStorePlugin)
            .add(crate::emote_order_store::EmoteOrderStorePlugin)
            .add(crate::keybinds_store::KeyAssignmentBindingsPlugin)
            .add(crate::option_store::OptionStorePlugin)
            .add(crate::ability_order_store::AbilityOrderStorePlugin)
            .add(crate::spell_order_store::SpellOrderStorePlugin)
            .add(crate::style_lock_store::StyleLockStorePlugin)
            .add(crate::view_zoom_store::ViewZoomStorePlugin)
            .add(crate::macro_store::MacroStorePlugin)
            .add(crate::equip_set_store::EquipmentSetStorePlugin)
            .add(crate::auction_sort_store::AuctionSortStorePlugin)
            .add(crate::recent_tell_store::RecentTellStorePlugin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::padbinds_store::PersistedPadBinds;
    use crate::platform::FormFactor;
    use kuluu_render::Preset;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "ffxi-client-configuration-{name}-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ))
    }

    fn damaged(name: &str) -> PathBuf {
        let path = tmp_path(name);
        std::fs::write(&path, b"{ not json").unwrap();
        path
    }

    fn graphics(path: &Path, profile: &PlatformProfile, baseline: bool) -> LoadedGraphics {
        let store = GraphicsStore::new(path);
        let stored = crate::graphics_store::load_or_default_from(&store);
        LoadedGraphics::prepare(stored, store, profile, baseline)
    }

    /// Camera values that an older build saved must not change the camera.
    #[test]
    fn stored_camera_values_do_not_override_the_baseline() {
        let path = tmp_path("camera");
        std::fs::write(
            &path,
            br#"{"camera_spring": false, "camera_leash_yalms": 3.0}"#,
        )
        .unwrap();
        for baseline in [false, true] {
            let mut app = App::new();
            app.add_plugins((
                graphics(&path, &PlatformProfile::default(), baseline),
                kuluu_render::client_settings::ClientSettingsPlugin,
            ));
            assert_eq!(
                *app.world().resource::<CameraPreferences>(),
                CameraPreferences::default()
            );
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn saved_settings_round_trip_through_each_domain() {
        let path = tmp_path("graphics");
        let saved = StoredSettings {
            graphics: GraphicsSettings {
                fullscreen: true,
                ..default()
            },
            hud: HudSettings {
                ui_scale: 1.5,
                ..default()
            },
            ..default()
        };
        GraphicsStore::new(&path).save(&saved).unwrap();
        let loaded = graphics(&path, &PlatformProfile::default(), false);
        assert_eq!(loaded.hud.ui_scale, 1.5);
        assert!(loaded.settings.fullscreen);
        let _ = std::fs::remove_file(&path);

        let path = tmp_path("audio");
        let saved = AudioMuteState {
            bgm: true,
            master: 0.25,
            ..default()
        };
        AudioStore::new(&path).save(&saved).unwrap();
        assert_eq!(
            crate::audio_store::load_or_default_from(&AudioStore::new(&path)),
            saved
        );
        let _ = std::fs::remove_file(&path);

        let path = tmp_path("keybinds");
        let saved = PersistedKeybinds::from_preset(Preset::Standard);
        KeybindsStore::new(&path).save(&saved).unwrap();
        let (_, loaded) = crate::keybinds_store::load_or_default_from(&KeybindsStore::new(&path));
        assert_eq!(loaded, saved);
        let _ = std::fs::remove_file(&path);

        let path = tmp_path("pad");
        let saved = PersistedPadBinds {
            invert_camera_y: Some(!PadBindings::retail().invert_camera_y),
            ..default()
        };
        PadBindsStore::new(&path).save(&saved).unwrap();
        assert_eq!(
            crate::padbinds_store::load_or_default_from(&PadBindsStore::new(&path)),
            saved.into_bindings()
        );
        let _ = std::fs::remove_file(&path);
    }

    fn defaults_from_every_domain(path_of: impl Fn(&str) -> PathBuf, kept: bool) {
        let check = |path: &Path| {
            let mut aside = path.as_os_str().to_owned();
            aside.push(".damaged");
            let aside = PathBuf::from(aside);
            assert!(!path.exists());
            assert_eq!(aside.exists(), kept);
            let _ = std::fs::remove_file(aside);
        };
        let path = path_of("graphics");
        assert_eq!(
            graphics(&path, &PlatformProfile::default(), false).settings,
            GraphicsSettings::default()
        );
        check(&path);
        let path = path_of("audio");
        assert_eq!(
            crate::audio_store::load_or_default_from(&AudioStore::new(&path)),
            AudioMuteState::default()
        );
        check(&path);
        let path = path_of("keybinds");
        let (_, keys) = crate::keybinds_store::load_or_default_from(&KeybindsStore::new(&path));
        assert_eq!(keys, PersistedKeybinds::from_preset(Preset::FIRST_RUN));
        check(&path);
        let path = path_of("pad");
        assert_eq!(
            crate::padbinds_store::load_or_default_from(&PadBindsStore::new(&path)),
            PadBindings::retail()
        );
        check(&path);
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        defaults_from_every_domain(tmp_path, false);
    }

    #[test]
    fn a_damaged_file_gives_the_defaults_and_is_kept_aside() {
        defaults_from_every_domain(damaged, true);
    }

    /// A read-only setting file still loads, and a save reports an error and
    /// leaves its bytes.
    #[test]
    fn a_read_only_file_loads_and_is_not_overwritten() {
        let lock = |path: &Path| {
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(path, permissions).unwrap();
            std::fs::read(path).unwrap()
        };
        let path = tmp_path("readonly-graphics");
        let store = GraphicsStore::new(&path);
        store.save(&StoredSettings::default()).unwrap();
        let bytes = lock(&path);
        assert_eq!(
            graphics(&path, &PlatformProfile::default(), false).settings,
            GraphicsSettings::default()
        );
        assert!(store.save(&StoredSettings::default()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let _ = std::fs::remove_file(&path);

        let path = tmp_path("readonly-audio");
        let store = AudioStore::new(&path);
        let saved = AudioMuteState {
            master: 0.25,
            ..default()
        };
        store.save(&saved).unwrap();
        let bytes = lock(&path);
        assert_eq!(crate::audio_store::load_or_default_from(&store), saved);
        assert!(store.save(&AudioMuteState::default()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_handheld_fills_the_screen_only_until_settings_are_saved() {
        let deck = PlatformProfile {
            form_factor: FormFactor::SteamDeck,
            ..PlatformProfile::default()
        };
        let path = tmp_path("deck");
        assert!(graphics(&path, &deck, false).settings.fullscreen);
        GraphicsStore::new(&path)
            .save(&StoredSettings::default())
            .unwrap();
        assert!(!graphics(&path, &deck, false).settings.fullscreen);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_baseline_load_keeps_the_tabbed_layout_for_the_next_save() {
        let path = tmp_path("layout");
        GraphicsStore::new(&path)
            .save(&StoredSettings {
                hud: HudSettings {
                    chat_layout: ChatLayout::Tabbed,
                    ..default()
                },
                ..default()
            })
            .unwrap();
        let loaded = graphics(&path, &PlatformProfile::default(), true);
        assert_eq!(loaded.hud.chat_layout, ChatLayout::Unified);
        assert_eq!(loaded.preserved_chat_layout, Some(ChatLayout::Tabbed));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn launch_mute_silences_both_categories_and_keeps_the_volume() {
        let saved = AudioMuteState {
            master: 0.5,
            ..default()
        };
        let muted = AudioConfigurationPlugin::new(saved, AudioStore::new(tmp_path("mute")), true);
        assert!(muted.state.bgm && muted.state.sfx);
        assert_eq!(muted.state.master, 0.5);
    }

    #[test]
    fn a_domain_writes_its_file_only_with_its_persistence_member() {
        for persist in [false, true] {
            let graphics_path = tmp_path("persist-graphics");
            let audio_path = tmp_path("persist-audio");
            let mut app = App::new();
            app.add_plugins((
                graphics(&graphics_path, &PlatformProfile::default(), false),
                AudioConfigurationPlugin::new(default(), AudioStore::new(&audio_path), false),
            ));
            if persist {
                app.add_plugins((GraphicsPersistencePlugin, AudioPersistencePlugin));
            }
            app.update();
            assert_eq!(graphics_path.exists(), persist);
            assert_eq!(audio_path.exists(), persist);
            let _ = std::fs::remove_file(&graphics_path);
            let _ = std::fs::remove_file(&audio_path);
        }
    }

    #[test]
    fn keybinds_are_written_only_with_their_persistence_member() {
        for persist in [false, true] {
            let path = tmp_path("persist-keybinds");
            let persisted = PersistedKeybinds::from_preset(Preset::FIRST_RUN);
            let mut app = App::new();
            app.add_plugins(KeybindsConfigurationPlugin {
                bindings: persisted.clone().into_bindings(),
                persisted,
                store: KeybindsStore::new(&path),
            });
            if persist {
                app.add_plugins(KeybindsPersistencePlugin);
            }
            app.update();
            assert!(!path.exists(), "startup writes nothing");
            app.world_mut()
                .resource_mut::<KeybindsStateRes>()
                .apply_preset(Preset::Standard);
            app.update();
            assert_eq!(path.exists(), persist);
            let _ = std::fs::remove_file(&path);
        }
    }

    #[test]
    fn each_persistence_member_can_be_disabled_alone() {
        let path = tmp_path("group");
        let group = ClientConfigurationPlugins {
            graphics: graphics(&path, &PlatformProfile::default(), false),
            audio: AudioConfigurationPlugin::new(default(), AudioStore::new(&path), false),
            keybinds: KeybindsConfigurationPlugin {
                bindings: PersistedKeybinds::from_preset(Preset::FIRST_RUN).into_bindings(),
                persisted: PersistedKeybinds::from_preset(Preset::FIRST_RUN),
                store: KeybindsStore::new(&path),
            },
            pad: PadBindsConfigurationPlugin {
                bindings: PadBindings::retail(),
                store: PadBindsStore::new(&path),
            },
        }
        .build()
        .disable::<AudioPersistencePlugin>();
        assert!(group.enabled::<GraphicsPersistencePlugin>());
        assert!(!group.enabled::<AudioPersistencePlugin>());
        assert!(group.enabled::<AudioConfigurationPlugin>());
    }
}
