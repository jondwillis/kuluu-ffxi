//! The one owner of the client's setting files at startup: what is loaded, when, and which
//! domain writes its file back.
//!
//! The graphics file is loaded ahead of the window, which opens in the saved mode
//! ([`LoadedGraphics`]). Every other domain reads its file when its `*ConfigurationPlugin`
//! member builds. The stores own their paths, formats and defaults, and keep a damaged file
//! aside as `<name>.damaged`. Disable a `*PersistencePlugin` member to run a domain read-only;
//! disable its `*ConfigurationPlugin` member too, and the domain touches no file. The marker
//! domain's pair is `MarkerStorePlugin` and `MarkerPersistencePlugin`. Every other store has a
//! loading member and a persistence member of its own, most of them a
//! [`StorePersistencePlugin`]. The installed DAT overlay list is written only by the
//! `//overlay` command.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use kuluu_render::audio::AudioMuteState;
use kuluu_render::camera_preferences::CameraPreferences;
use kuluu_render::hud_settings::ChatLayout;
use kuluu_render::{GraphicsSettings, HudSettings, InputFeedbackSettings};

use crate::audio_store::{AudioStateRes, AudioStore};
use crate::deferred_write::StorePersistencePlugin;
use crate::graphics_store::{GraphicsStateRes, GraphicsStore, StoredSettings};
use crate::keybinds_store::{KeybindsStateRes, KeybindsStore};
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

/// Loads `audio.json` from `store`, or from the client's own path without one.
struct AudioConfigurationPlugin {
    mute: bool,
    store: Option<AudioStore>,
}

impl Plugin for AudioConfigurationPlugin {
    fn build(&self, app: &mut App) {
        let (saved, store) = match &self.store {
            Some(store) => (
                crate::audio_store::load_or_default_from(store),
                store.clone(),
            ),
            None => crate::audio_store::load_or_default(),
        };
        // `--mute` wins over the file for both categories; the saved master volume stays.
        let state = if self.mute {
            AudioMuteState {
                bgm: true,
                sfx: true,
                ..saved
            }
        } else {
            saved
        };
        app.insert_resource(state)
            .insert_resource(AudioStateRes { store });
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

/// Loads `keybinds.json` from `store`, or from the client's own path without one.
struct KeybindsConfigurationPlugin {
    store: Option<KeybindsStore>,
}

impl Plugin for KeybindsConfigurationPlugin {
    fn build(&self, app: &mut App) {
        let ((bindings, persisted), store) = match &self.store {
            Some(store) => (
                crate::keybinds_store::load_or_default_from(store),
                store.clone(),
            ),
            None => (
                crate::keybinds_store::load_or_default(),
                KeybindsStore::new(
                    KeybindsStore::default_path()
                        .unwrap_or_else(|_| std::env::temp_dir().join("ffxi-keybinds.json")),
                ),
            ),
        };
        app.insert_resource(bindings)
            .insert_resource(KeybindsStateRes { store, persisted });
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

/// Loads `gamepad.json` from `store`, or from the client's own path without one.
struct PadBindsConfigurationPlugin {
    store: Option<PadBindsStore>,
}

impl Plugin for PadBindsConfigurationPlugin {
    fn build(&self, app: &mut App) {
        let (bindings, store) = match &self.store {
            Some(store) => (
                crate::padbinds_store::load_or_default_from(store),
                store.clone(),
            ),
            None => crate::padbinds_store::load_or_default(),
        };
        app.insert_resource(bindings)
            .insert_resource(PadBindsStoreRes(store));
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
    pub(super) fn new(graphics: LoadedGraphics, mute: bool) -> Self {
        Self {
            graphics,
            audio: AudioConfigurationPlugin { mute, store: None },
            keybinds: KeybindsConfigurationPlugin { store: None },
            pad: PadBindsConfigurationPlugin { store: None },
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
            .add(crate::marker_store::MarkerStorePlugin::default())
            .add(crate::marker_store::MarkerPersistencePlugin)
            .add(crate::item_order_store::ItemOrderStorePlugin)
            .add(StorePersistencePlugin::<
                crate::item_order_store::ItemOrderStoreRes,
            >::default())
            .add(StorePersistencePlugin::<
                crate::item_order_store::StorageOrderStoreRes,
            >::default())
            .add(crate::emote_order_store::EmoteOrderStorePlugin)
            .add(StorePersistencePlugin::<
                crate::emote_order_store::EmoteOrderStoreRes,
            >::default())
            .add(crate::keybinds_store::KeyAssignmentBindingsPlugin)
            .add(crate::option_store::OptionStorePlugin)
            .add(StorePersistencePlugin::<crate::option_store::OptionStoreRes>::default())
            .add(crate::ability_order_store::AbilityOrderStorePlugin)
            .add(StorePersistencePlugin::<
                crate::ability_order_store::AbilityOrderStoreRes,
            >::default())
            .add(crate::spell_order_store::SpellOrderStorePlugin)
            .add(StorePersistencePlugin::<
                crate::spell_order_store::SpellOrderStoreRes,
            >::default())
            .add(crate::style_lock_store::StyleLockStorePlugin)
            .add(StorePersistencePlugin::<
                crate::style_lock_store::StyleLockStoreRes,
            >::default())
            .add(crate::view_zoom_store::ViewZoomStorePlugin)
            .add(StorePersistencePlugin::<
                crate::view_zoom_store::ViewZoomStoreRes,
            >::default())
            .add(StorePersistencePlugin::<super::config_pages::ConfigStoreRes>::default())
            .add(crate::macro_store::MacroStorePlugin)
            .add(crate::macro_store::MacroPersistencePlugin)
            .add(crate::equip_set_store::EquipmentSetStorePlugin)
            .add(crate::equip_set_store::EquipmentSetPersistencePlugin)
            .add(crate::auction_sort_store::AuctionSortStorePlugin)
            .add(crate::auction_sort_store::AuctionSortPersistencePlugin)
            .add(crate::recent_tell_store::RecentTellStorePlugin)
            .add(crate::recent_tell_store::RecentTellPersistencePlugin)
            .add(crate::synthesis_history_store::SynthesisHistoryStorePlugin)
            .add(StorePersistencePlugin::<
                crate::synthesis_history_store::SynthesisHistoryStoreRes,
            >::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keybinds_store::PersistedKeybinds;
    use crate::padbinds_store::PersistedPadBinds;
    use crate::platform::FormFactor;
    use kuluu_render::{PadBindings, Preset};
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
        let path = tmp_path("mute");
        AudioStore::new(&path)
            .save(&AudioMuteState {
                master: 0.5,
                ..default()
            })
            .unwrap();
        let mut app = App::new();
        app.add_plugins(AudioConfigurationPlugin {
            mute: true,
            store: Some(AudioStore::new(&path)),
        });
        let state = app.world().resource::<AudioMuteState>();
        assert!(state.bgm && state.sfx);
        assert_eq!(state.master, 0.5);
        let _ = std::fs::remove_file(&path);
    }

    /// A damaged file shows a read: loading it renames it.
    #[test]
    fn a_composition_without_a_domains_members_touches_no_file() {
        for compose in [false, true] {
            let paths = [
                damaged("untouched-audio"),
                damaged("untouched-keybinds"),
                damaged("untouched-pad"),
            ];
            let audio = AudioConfigurationPlugin {
                mute: false,
                store: Some(AudioStore::new(&paths[0])),
            };
            let keybinds = KeybindsConfigurationPlugin {
                store: Some(KeybindsStore::new(&paths[1])),
            };
            let pad = PadBindsConfigurationPlugin {
                store: Some(PadBindsStore::new(&paths[2])),
            };
            let mut app = App::new();
            if compose {
                app.add_plugins((audio, keybinds, pad));
            }
            app.add_plugins((
                GraphicsPersistencePlugin,
                AudioPersistencePlugin,
                KeybindsPersistencePlugin,
                PadBindsPersistencePlugin,
            ));
            app.update();
            for path in paths {
                let mut aside = path.as_os_str().to_owned();
                aside.push(".damaged");
                let aside = PathBuf::from(aside);
                assert_eq!(aside.exists(), compose);
                if !compose {
                    assert_eq!(std::fs::read(&path).unwrap(), b"{ not json");
                }
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::remove_file(aside);
            }
        }
    }

    /// The markers of a character load with or without the persistence member, and only that
    /// member writes an edit back.
    #[test]
    fn marker_persistence_can_be_omitted_without_losing_the_load() {
        use crate::marker_store::{MarkerPersistencePlugin, MarkerStore, MarkerStorePlugin};
        use kuluu_render::hud::map_screen::{MapMarker, MapMarkers};
        const CHAR_ID: u32 = 7;
        let marker = |label: &str| {
            let at = kuluu_snapshot::Vec3 {
                x: 1.0,
                y: 0.0,
                z: 2.0,
            };
            MapMarker::at(at, label)
        };
        for persists in [false, true] {
            let path = tmp_path("markers");
            let by_zone = [(231u16, vec![marker("Home")])].into_iter().collect();
            MarkerStore::new(&path).save_for(CHAR_ID, &by_zone).unwrap();
            let saved = std::fs::read(&path).unwrap();

            let mut app = App::new();
            app.insert_resource(kuluu_render::snapshot::SceneState {
                snapshot: kuluu_snapshot::SceneSnapshot {
                    self_char_id: Some(CHAR_ID),
                    ..default()
                },
                ..default()
            })
            .insert_resource(MapMarkers::default())
            .add_plugins(MarkerStorePlugin {
                store: Some(MarkerStore::new(&path)),
            });
            if persists {
                app.add_plugins(MarkerPersistencePlugin);
            }
            app.update();
            assert!(app
                .world()
                .resource::<MapMarkers>()
                .by_zone
                .contains_key(&231));

            app.world_mut()
                .resource_mut::<MapMarkers>()
                .by_zone
                .insert(100, vec![marker("AH")]);
            app.update();
            app.world_mut().write_message(AppExit::Success);
            app.update();
            if persists {
                let stored = MarkerStore::new(&path).load_for(CHAR_ID).unwrap();
                assert!(stored.contains_key(&100));
            } else {
                assert_eq!(std::fs::read(&path).unwrap(), saved);
            }
            let _ = std::fs::remove_file(&path);
        }
    }

    /// The stores in the install's USER folder load with or without their persistence
    /// member, and only that member writes their files.
    #[test]
    fn retail_stores_write_only_with_their_persistence_member() {
        use crate::auction_sort_store::{AuctionSortPersistencePlugin, AuctionSortStorePlugin};
        use crate::equip_set_store::{EquipmentSetPersistencePlugin, EquipmentSetStorePlugin};
        use crate::macro_store::{MacroPersistencePlugin, MacroStorePlugin};
        use crate::recent_tell_store::{
            RecentTellPersistencePlugin, RecentTellStorePlugin, RecentTells,
        };
        use kuluu_render::hud::auction::sort_memory::SortKey;
        use kuluu_render::hud::auction::AuctionScreenState;
        use kuluu_render::hud::equip_set::EquipmentSets;
        use kuluu_render::hud::item_dat_root::ItemDatRoot;
        use kuluu_render::hud::macro_bar::MacroLibrary;
        use kuluu_render::snapshot::SceneState;
        const CHAR_ID: u32 = 7;

        for persists in [false, true] {
            let install = tempfile::tempdir().unwrap();
            std::fs::write(install.path().join("VTABLE.DAT"), [1]).unwrap();
            std::fs::write(install.path().join("FTABLE.DAT"), [0, 0]).unwrap();
            let root = ffxi_dat::DatRoot::open(install.path())
                .unwrap()
                .with_overlays(Vec::new());
            let mut scene = SceneState::default();
            scene.snapshot.self_char_id = Some(CHAR_ID);

            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .insert_state(super::super::AppPhase::InGame)
                .insert_resource(scene)
                .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
                .add_plugins((
                    MacroStorePlugin,
                    EquipmentSetStorePlugin,
                    AuctionSortStorePlugin,
                    RecentTellStorePlugin,
                ));
            if persists {
                app.add_plugins((
                    MacroPersistencePlugin,
                    EquipmentSetPersistencePlugin,
                    AuctionSortPersistencePlugin,
                    RecentTellPersistencePlugin,
                ));
            }
            app.update();

            let world = app.world_mut();
            world.resource_mut::<MacroLibrary>().dirty.push(0);
            world.resource_mut::<EquipmentSets>().dirty_pages.insert(0);
            world.resource_mut::<RecentTells>().record("Bo");
            let mut auction = world.resource_mut::<AuctionScreenState>();
            auction.active = true;
            auction.sort_memory.stale = true;
            app.update();
            app.world_mut()
                .resource_mut::<AuctionScreenState>()
                .sort_memory
                .choose(18, SortKey::Level);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_generation += 1;
            app.update();

            let dir = crate::macro_store::user_dir(install.path(), CHAR_ID);
            for file in [
                crate::macro_store::set_file_name(0),
                crate::equip_set_store::page_file_name(0),
                crate::auction_sort_store::FILE_NAME.to_string(),
                crate::recent_tell_store::FILE_NAME.to_string(),
            ] {
                assert_eq!(dir.join(&file).exists(), persists, "{file}");
            }
        }
    }

    /// Omitting one persistence member leaves its file unwritten, so no other system writes
    /// it. The files that are written hold the normalized values.
    #[test]
    fn each_domain_has_one_writer_that_saves_accepted_changes() {
        const DOMAINS: usize = 4;
        for omitted in 0..=DOMAINS {
            let paths: [PathBuf; DOMAINS] = ["graphics", "audio", "keybinds", "pad"].map(tmp_path);
            GraphicsStore::new(&paths[0])
                .save(&StoredSettings {
                    hud: HudSettings {
                        chat_layout: ChatLayout::Tabbed,
                        ..default()
                    },
                    ..default()
                })
                .unwrap();
            let mut app = App::new();
            app.add_plugins((
                graphics(&paths[0], &PlatformProfile::default(), true),
                AudioConfigurationPlugin {
                    mute: false,
                    store: Some(AudioStore::new(&paths[1])),
                },
                KeybindsConfigurationPlugin {
                    store: Some(KeybindsStore::new(&paths[2])),
                },
                PadBindsConfigurationPlugin {
                    store: Some(PadBindsStore::new(&paths[3])),
                },
            ));
            if omitted != 0 {
                app.add_plugins(GraphicsPersistencePlugin);
            }
            if omitted != 1 {
                app.add_plugins(AudioPersistencePlugin);
            }
            if omitted != 2 {
                app.add_plugins(KeybindsPersistencePlugin);
            }
            if omitted != 3 {
                app.add_plugins(PadBindsPersistencePlugin);
            }
            app.update();
            assert!(!paths[2].exists() && !paths[3].exists(), "nothing changed");
            for path in &paths {
                let _ = std::fs::remove_file(path);
            }

            let inverted = !PadBindings::retail().invert_camera_y;
            app.world_mut().resource_mut::<HudSettings>().ui_scale = 1.5;
            app.world_mut().resource_mut::<AudioMuteState>().master = 0.25;
            app.world_mut()
                .resource_mut::<KeybindsStateRes>()
                .apply_preset(Preset::Standard);
            app.world_mut()
                .resource_mut::<PadBindings>()
                .invert_camera_y = inverted;
            app.update();

            for (domain, path) in paths.iter().enumerate() {
                assert_eq!(path.exists(), domain != omitted, "{}", path.display());
            }
            if omitted == DOMAINS {
                let saved = GraphicsStore::new(&paths[0]).load().unwrap().unwrap();
                assert_eq!(saved.hud.ui_scale, 1.5);
                assert_eq!(saved.hud.chat_layout, ChatLayout::Tabbed);
                let saved = crate::audio_store::load_or_default_from(&AudioStore::new(&paths[1]));
                assert_eq!(saved.master, 0.25);
                assert_eq!(
                    KeybindsStore::new(&paths[2]).load().unwrap(),
                    Some(PersistedKeybinds::from_preset(Preset::Standard))
                );
                let saved =
                    crate::padbinds_store::load_or_default_from(&PadBindsStore::new(&paths[3]));
                assert_eq!(saved.invert_camera_y, inverted);
            }
            for path in &paths {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    #[test]
    fn each_persistence_member_can_be_disabled_alone() {
        let path = tmp_path("group");
        let group = ClientConfigurationPlugins {
            graphics: graphics(&path, &PlatformProfile::default(), false),
            audio: AudioConfigurationPlugin {
                mute: false,
                store: Some(AudioStore::new(&path)),
            },
            keybinds: KeybindsConfigurationPlugin {
                store: Some(KeybindsStore::new(&path)),
            },
            pad: PadBindsConfigurationPlugin {
                store: Some(PadBindsStore::new(&path)),
            },
        }
        .build()
        .disable::<AudioPersistencePlugin>();
        assert!(group.enabled::<GraphicsPersistencePlugin>());
        assert!(!group.enabled::<AudioPersistencePlugin>());
        assert!(group.enabled::<AudioConfigurationPlugin>());
    }
}
