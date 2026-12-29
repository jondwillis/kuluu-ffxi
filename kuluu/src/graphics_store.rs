use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bevy::prelude::{DetectChanges, Local, Res, Resource};
use kuluu_render::camera_preferences::CameraPreferences;
use kuluu_render::hud_settings::{ChatLayout, MAX_UI_SCALE, MIN_UI_SCALE};
use kuluu_render::{GraphicsSettings, HudSettings, InputFeedbackSettings};
use serde::Serialize;

/// Everything `graphics.json` holds: one flat object whose keys belong to separate setting
/// domains.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StoredSettings {
    #[serde(flatten)]
    pub graphics: GraphicsSettings,
    /// Kept as written and never applied; see [`CameraPreferences`].
    #[serde(flatten)]
    pub camera: CameraPreferences,
    #[serde(flatten)]
    pub feedback: InputFeedbackSettings,
    #[serde(flatten)]
    pub hud: HudSettings,
}

#[derive(Resource, Debug, Clone)]
pub struct GraphicsStateRes {
    pub store: GraphicsStore,
    /// The layout [`hide_enhanced_chat_layout`] replaced, written back while
    /// the live layout is still its unified stand-in, so switching profiles
    /// does not lose it.
    pub preserved_chat_layout: Option<ChatLayout>,
    /// The camera values of the file, written back unchanged.
    pub stored_camera: CameraPreferences,
}

#[derive(Debug, Clone)]
pub struct GraphicsStore {
    path: PathBuf,
}

impl GraphicsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_path() -> Result<PathBuf> {
        kuluu_session::config_dir::config_file("graphics.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Option<StoredSettings>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                let settings = parse_stored_settings(&bytes)
                    .with_context(|| format!("parse {}", self.path.display()))?;
                Ok(Some(settings))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("read {}", self.path.display())),
        }
    }

    pub fn save(&self, settings: &StoredSettings) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(settings).context("serialize graphics settings")?;
        crate::atomic_file::write_atomically(&self.path, &bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        Ok(())
    }
}

/// Deserialize one JSON value into `T`, or `None` when it is missing or
/// malformed — used by [`parse_stored_settings`] to salvage field-by-field.
fn take<T: serde::de::DeserializeOwned>(v: &serde_json::Value, key: &str) -> Option<T> {
    v.get(key)
        .and_then(|j| serde_json::from_value(j.clone()).ok())
}

/// Parse `graphics.json` leniently, field by field: one malformed value (a
/// hand-edited typo) defaults just that field instead of resetting the whole
/// store — which the persist system would then overwrite on the next change,
/// destroying every other valid setting. A syntactically broken document still
/// fails outright; there is nothing to salvage from it.
///
/// `ui_scale` is clamped to the menu's slot range 0.5..=2.0 (and NaN rejected)
/// on the way in: a persisted `"ui_scale": 100` would otherwise scale the HUD
/// into illegibility while nothing downstream bounds it.
///
/// `dlss_supported` is deliberately NOT read back — it is `#[serde(skip)]`
/// runtime capability, set by update_dlss_availability_system at startup.
/// The Retail+ gates (`dlss_menu_enabled`, `mob_hp_under`) DO
/// round-trip: they are user choices that must survive a restart (default off
/// when absent). A pre-rename file carries the former `dynamic_light_count`
/// key; both spellings load.
///
/// A file without `lighting_rows` predates the lamp rows of docs/lighting-and-shadow-model.md:
/// its `light_flicker` stays on only with point shadows. A stored shadowed count of 0 loads as
/// Lamp Shadows off with the default count.
///
/// A file without `fidelity` predates the fidelity axis and is migrated by
/// `GraphicsSettings::adopt_legacy_preset`. A Reference file whose levers leave
/// the Reference clamp (a hand edit) loads as Enhanced.
fn parse_stored_settings(bytes: &[u8]) -> Result<StoredSettings> {
    use kuluu_render::graphics_settings::{DEFAULT_SHADOWED_LIGHTS, SHADOWED_LIGHTS_SLOTS};
    use kuluu_render::{
        AaMode, CharacterRenderPath, DlssQuality, DynamicLights, FidelityMode, LampGlow,
        QualityPreset, TextureFiltering, ZoneLineDisplay,
    };
    const MAX_SHADOWED_LIGHTS: u32 = SHADOWED_LIGHTS_SLOTS[SHADOWED_LIGHTS_SLOTS.len() - 1];

    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    let mut s = GraphicsSettings::default();

    if let Some(x) = take::<QualityPreset>(&v, "preset") {
        s.preset = x;
    }
    if let Some(x) = take(&v, "shadow_map_size") {
        s.shadow_map_size = x;
    }
    if let Some(x) = take(&v, "shadow_cascade_count") {
        s.shadow_cascade_count = x;
    }
    if let Some(x) = take(&v, "shadow_max_distance") {
        s.shadow_max_distance = x;
    }
    if let Some(x) = take::<AaMode>(&v, "anti_aliasing") {
        s.anti_aliasing = x;
    }
    if let Some(x) = take::<DlssQuality>(&v, "dlss_quality") {
        s.dlss_quality = x;
    }
    if let Some(x) = take(&v, "neural_uplift") {
        s.neural_uplift = x;
    }
    if let Some(x) = take(&v, "nr_intensity") {
        s.nr_intensity = x;
    }
    if let Some(x) = take(&v, "nr_local_tone_strength") {
        s.nr_local_tone_strength = x;
    }
    if let Some(x) = take(&v, "nr_structure_strength") {
        s.nr_structure_strength = x;
    }
    if let Some(x) = take::<TextureFiltering>(&v, "texture_filtering") {
        s.texture_filtering = x;
    }
    if let Some(x) = take(&v, "bloom_intensity") {
        s.bloom_intensity = x;
    }
    if let Some(x) = take(&v, "volumetric_fog") {
        s.volumetric_fog = x;
    }
    if let Some(x) = take(&v, "fog_step_count") {
        s.fog_step_count = x;
    }
    if let Some(x) = take::<f32>(&v, "draw_distance_scale") {
        if x.is_finite() && x > 0.0 {
            s.draw_distance_scale = x;
        }
    }
    if let Some(x) = take(&v, "vsync") {
        s.vsync = x;
    }
    if let Some(x) = take(&v, "fps_cap") {
        s.fps_cap = x;
    }
    if let Some(x) = take(&v, "fov_deg") {
        s.fov_deg = x;
    }
    if let Some(x) = take::<DynamicLights>(&v, "dynamic_lights") {
        s.dynamic_lights = x;
    }
    if let Some(x) = take(&v, "shadowed_lights") {
        s.shadowed_lights = x;
    }
    // A file from before the Lamp Glow row drew the soft glow with point shadows. This reads
    // the stored mode, before the shadowed-count rule below can turn it off.
    s.lamp_glow =
        take::<LampGlow>(&v, "lamp_glow").unwrap_or(if s.dynamic_lights.point_shadows_enabled() {
            LampGlow::Soft
        } else {
            LampGlow::Authored
        });
    let older_lighting_rows = take::<u32>(&v, "lighting_rows").is_none();
    if let Some(x) = take(&v, "light_flicker") {
        s.light_flicker = x;
    }
    if older_lighting_rows {
        // Those rows defaulted flicker to on and acted on it only with point shadows.
        s.light_flicker =
            take(&v, "light_flicker").unwrap_or(true) && s.dynamic_lights.point_shadows_enabled();
    }
    if let Some(x) = take(&v, "model_light_count").or_else(|| take(&v, "dynamic_light_count")) {
        s.model_light_count = x;
    }
    if let Some(x) = take::<CharacterRenderPath>(&v, "character_render_path") {
        s.character_render_path = x;
    }
    if let Some(x) = take(&v, "realistic_character_lighting") {
        s.realistic_character_lighting = x;
    }
    if let Some(x) = take(&v, "faithful_shadow_receive") {
        s.faithful_shadow_receive = x;
    }
    if let Some(x) = take(&v, "character_shadow_cast") {
        s.character_shadow_cast = x;
    }
    if let Some(x) = take(&v, "zone_shadow_cast") {
        s.zone_shadow_cast = x;
    }
    if let Some(x) = take(&v, "depth_of_field") {
        s.depth_of_field = x;
    }
    if let Some(x) = take(&v, "dof_aperture_f_stops") {
        s.dof_aperture_f_stops = x;
    }
    if let Some(x) = take(&v, "enhanced_actor_arrival") {
        s.enhanced_actor_arrival = x;
    }
    if let Some(x) = take::<ZoneLineDisplay>(&v, "zone_line_display") {
        s.zone_line_display = x;
    }
    if let Some(x) = take(&v, "render_scale") {
        s.render_scale = x;
    }
    if let Some(x) = take(&v, "fullscreen") {
        s.fullscreen = x;
    }
    if let Some(x) = take(&v, "windowed_fullscreen") {
        s.windowed_fullscreen = x;
    }
    if let Some(x) = take(&v, "dlss_menu_enabled") {
        s.dlss_menu_enabled = x;
    }

    if s.shadowed_lights == 0 {
        s.dynamic_lights = DynamicLights::Vanilla;
        s.shadowed_lights = DEFAULT_SHADOWED_LIGHTS;
    }
    s.shadowed_lights = s.shadowed_lights.min(MAX_SHADOWED_LIGHTS);

    match take::<FidelityMode>(&v, "fidelity") {
        Some(x) => s.fidelity = x,
        None => s.adopt_legacy_preset(),
    }
    s.reconcile_fidelity();

    Ok(StoredSettings {
        graphics: s,
        camera: parse_camera(&v),
        feedback: parse_feedback(&v),
        hud: parse_hud(&v),
    })
}

fn parse_hud(v: &serde_json::Value) -> HudSettings {
    let default = HudSettings::default();
    HudSettings {
        chat_layout: take(v, "chat_layout").unwrap_or(default.chat_layout),
        debug_chat: take(v, "debug_chat").unwrap_or(default.debug_chat),
        ui_scale: take::<f32>(v, "ui_scale")
            .filter(|scale| scale.is_finite())
            .map_or(default.ui_scale, |scale| {
                scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE)
            }),
        mob_hp_under: take(v, "mob_hp_under").unwrap_or(default.mob_hp_under),
        minimap_radar: take(v, "minimap_radar").unwrap_or(default.minimap_radar),
    }
}

fn parse_feedback(v: &serde_json::Value) -> InputFeedbackSettings {
    let default = InputFeedbackSettings::default();
    InputFeedbackSettings {
        vibration: take(v, "vibration").unwrap_or(default.vibration),
        ignore_knockback_self: take(v, "ignore_knockback_self")
            .unwrap_or(default.ignore_knockback_self),
    }
}

fn parse_camera(v: &serde_json::Value) -> CameraPreferences {
    let default = CameraPreferences::default();
    CameraPreferences {
        spring: take(v, "camera_spring").unwrap_or(default.spring),
        leash_yalms: take(v, "camera_leash_yalms").unwrap_or(default.leash_yalms),
    }
}

/// Draws Kuluu's Tabbed layout as the unified log in the baseline profile, which
/// has no row that selects or leaves it, and returns the replaced layout. The
/// reference's Multi-window layouts stay: the baseline Config page reads and
/// writes them.
pub fn hide_enhanced_chat_layout(live: &mut ChatLayout) -> Option<ChatLayout> {
    (*live == ChatLayout::Tabbed).then(|| std::mem::replace(live, ChatLayout::Unified))
}

pub fn load_or_default() -> (StoredSettings, GraphicsStore) {
    let path = match GraphicsStore::default_path() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "graphics: no config dir; using High preset");
            return (
                StoredSettings::default(),
                GraphicsStore::new(std::env::temp_dir().join("ffxi-graphics.json")),
            );
        }
    };
    let store = GraphicsStore::new(path);
    (load_or_default_from(&store), store)
}

/// The settings `store` holds, or the defaults when its file is missing or damaged. A damaged
/// file is set aside so the next save cannot replace it.
pub fn load_or_default_from(store: &GraphicsStore) -> StoredSettings {
    match store.load() {
        Ok(Some(settings)) => settings,
        Ok(None) => StoredSettings::default(),
        Err(e) => {
            crate::atomic_file::set_aside_damaged(store.path(), "graphics", &e);
            StoredSettings::default()
        }
    }
}

/// The only writer of `graphics.json`: gathers every domain and writes the file when one of
/// their values differs from the last save.
pub fn persist_graphics_on_change(
    settings: Res<GraphicsSettings>,
    feedback: Res<InputFeedbackSettings>,
    hud: Res<HudSettings>,
    state: Res<GraphicsStateRes>,
    mut last_saved: Local<Option<StoredSettings>>,
) {
    if !(settings.is_changed() || feedback.is_changed() || hud.is_changed()) {
        return;
    }
    let mut stored = StoredSettings {
        graphics: settings.clone(),
        camera: state.stored_camera.clone(),
        feedback: feedback.clone(),
        hud: hud.clone(),
    };
    if let Some(layout) = state.preserved_chat_layout {
        if stored.hud.chat_layout == ChatLayout::Unified {
            stored.hud.chat_layout = layout;
        }
    }
    // A write can mark a domain changed without changing a value. Only a content
    // difference is worth a disk write.
    if last_saved.as_ref() == Some(&stored) {
        return;
    }
    if let Err(e) = state.store.save(&stored) {
        tracing::warn!(
            path = %state.store.path().display(),
            error = %e,
            "graphics: failed to persist settings",
        );
        return;
    }
    *last_saved = Some(stored);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;
    use kuluu_render::{GraphicsField, HudField, MinimapRadar, QualityPreset};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path() -> PathBuf {
        let mut p = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        p.push(format!(
            "ffxi-graphics-store-{}-{:?}-{stamp}.json",
            std::process::id(),
            std::thread::current().id(),
        ));
        p
    }

    fn parse_graphics(bytes: &[u8]) -> anyhow::Result<GraphicsSettings> {
        parse_stored_settings(bytes).map(|stored| stored.graphics)
    }

    /// Every domain at its default, saved to `store` on a change.
    fn persisting_app(store: &GraphicsStore) -> App {
        let mut app = App::new();
        app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin)
            .insert_resource(GraphicsStateRes {
                store: store.clone(),
                preserved_chat_layout: None,
                stored_camera: default(),
            })
            .add_systems(Update, persist_graphics_on_change);
        app
    }

    /// `settings` with every other domain at its default.
    fn stored(settings: &GraphicsSettings) -> StoredSettings {
        StoredSettings {
            graphics: settings.clone(),
            ..default()
        }
    }

    /// `hud` with every other domain at its default.
    fn stored_hud(hud: HudSettings) -> StoredSettings {
        StoredSettings { hud, ..default() }
    }

    /// Every key of an older flat file loads into its domain and is saved under the same key,
    /// so no key moves, disappears or appears twice.
    #[test]
    fn hud_values_keep_their_keys_and_leave_graphics_alone() {
        let legacy = br#"{"preset": "Low", "chat_layout": "Vertical", "debug_chat": true,
            "ui_scale": 1.25, "mob_hp_under": true, "minimap_radar": "Enhanced"}"#;
        let loaded = parse_stored_settings(legacy).unwrap();
        assert_eq!(
            loaded.hud,
            HudSettings {
                chat_layout: ChatLayout::Vertical,
                debug_chat: true,
                ui_scale: 1.25,
                mob_hp_under: true,
                minimap_radar: MinimapRadar::Enhanced,
            }
        );
        let without_hud = parse_stored_settings(br#"{"preset": "Low"}"#).unwrap();
        assert_eq!(loaded.graphics, without_hud.graphics);

        let text = serde_json::to_string(&loaded).unwrap();
        for key in [
            "chat_layout",
            "debug_chat",
            "ui_scale",
            "mob_hp_under",
            "minimap_radar",
            "vibration",
            "ignore_knockback_self",
            "camera_spring",
            "camera_leash_yalms",
        ] {
            assert_eq!(text.matches(&format!("\"{key}\":")).count(), 1, "{key}");
        }
        assert_eq!(parse_stored_settings(text.as_bytes()).unwrap(), loaded);
    }

    /// An older file's camera values stay in the file, under their keys, through a load and
    /// the save that follows a graphics change.
    #[test]
    fn legacy_camera_values_stay_in_the_file() {
        let store = GraphicsStore::new(tmp_path());
        std::fs::write(
            store.path(),
            br#"{"preset": "Low", "camera_spring": false, "camera_leash_yalms": 1.5}"#,
        )
        .unwrap();
        let loaded = store.load().unwrap().expect("present");
        let legacy = CameraPreferences {
            spring: false,
            leash_yalms: 1.5,
        };
        assert_eq!(loaded.camera, legacy);

        let mut app = App::new();
        app.insert_resource(loaded.graphics)
            .insert_resource(loaded.feedback)
            .insert_resource(loaded.hud)
            .insert_resource(GraphicsStateRes {
                store: store.clone(),
                preserved_chat_layout: None,
                stored_camera: loaded.camera,
            })
            .add_systems(Update, persist_graphics_on_change);
        app.world_mut().resource_mut::<GraphicsSettings>().fps_cap = 30;
        app.update();
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(file["fps_cap"], 30);
        assert_eq!(file["camera_spring"], false);
        assert_eq!(file["camera_leash_yalms"], 1.5);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn luminous_arrival_roundtrips_through_lenient_store_parser() {
        let settings = GraphicsSettings {
            enhanced_actor_arrival: true,
            ..default()
        };
        let parsed = parse_graphics(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(parsed.enhanced_actor_arrival);
        assert!(!parse_graphics(b"{}").unwrap().enhanced_actor_arrival);
    }

    /// The feedback values load from the keys an older build wrote, are saved under the same
    /// keys, and are written when only they change.
    #[test]
    fn feedback_values_keep_their_keys_and_leave_graphics_alone() {
        let legacy = br#"{"preset": "Low", "vibration": false, "ignore_knockback_self": true}"#;
        let loaded = parse_stored_settings(legacy).unwrap();
        assert_eq!(
            loaded.feedback,
            InputFeedbackSettings {
                vibration: false,
                ignore_knockback_self: true,
            }
        );
        assert_eq!(
            parse_stored_settings(b"{}").unwrap().feedback,
            InputFeedbackSettings::default()
        );

        let store = GraphicsStore::new(tmp_path());
        let mut app = persisting_app(&store);
        app.update();
        let before = store.load().unwrap().expect("written");
        app.world_mut()
            .resource_mut::<InputFeedbackSettings>()
            .vibration = false;
        app.update();
        let after = store.load().unwrap().expect("written");
        assert!(!after.feedback.vibration);
        assert_eq!(after.graphics, before.graphics);
        let file: serde_json::Value =
            serde_json::from_slice(&std::fs::read(store.path()).unwrap()).unwrap();
        assert_eq!(file["vibration"], false);
        assert_eq!(file["ignore_knockback_self"], false);
        std::fs::remove_file(store.path()).ok();
    }

    /// Chat Layout and Debug chat are saved with the file, so each must load
    /// back (kuluu-next-imes: the parser skipped them and the first-frame
    /// persist then wrote Unified over the saved choice).
    #[test]
    fn chat_layout_and_debug_chat_survive_a_reload() {
        for layout in ChatLayout::SLOTS.iter().copied() {
            let settings = stored_hud(HudSettings {
                chat_layout: layout,
                debug_chat: true,
                ..default()
            });
            let parsed = parse_stored_settings(&serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(parsed, settings);
        }
        assert_eq!(
            parse_stored_settings(b"{}").unwrap().hud,
            HudSettings::default()
        );
    }

    /// Files written before the fidelity axis load. Minimum becomes Reference
    /// Minimum with the zone lamps; other presets keep their levers on Enhanced.
    #[test]
    fn graphics_json_without_fidelity_migrates() {
        use kuluu_render::{DynamicLights, FidelityMode};

        let legacy_minimum = br#"{"preset": "Minimum", "fps_cap": 30, "ui_scale": 1.5,
            "dynamic_lights": "Off", "draw_distance_scale": 0.5, "shadowed_lights": 0,
            "light_flicker": false, "model_light_count": 4, "shadow_max_distance": 100.0,
            "faithful_shadow_receive": false}"#;
        let stored = parse_stored_settings(legacy_minimum).unwrap();
        assert_eq!(stored.hud.ui_scale, 1.5);
        let loaded = stored.graphics;
        let mut expected =
            GraphicsSettings::for_level(QualityPreset::Minimum, FidelityMode::Reference);
        expected.fps_cap = 30;
        assert_eq!(loaded, expected);
        assert_eq!(loaded.dynamic_lights, DynamicLights::Vanilla);

        for preset in [
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
            QualityPreset::Ultra,
            QualityPreset::Maximum,
        ] {
            let old = GraphicsSettings::for_preset(preset);
            let mut v = serde_json::to_value(&old).unwrap();
            v.as_object_mut().unwrap().remove("fidelity");
            let loaded = parse_graphics(&serde_json::to_vec(&v).unwrap()).unwrap();
            assert_eq!(loaded, old, "{preset:?}");
            assert_eq!(loaded.fidelity, FidelityMode::Enhanced);
        }

        let custom = br#"{"preset": "Custom", "bloom_intensity": 0.08}"#;
        let loaded = parse_graphics(custom).unwrap();
        assert_eq!(loaded.fidelity, FidelityMode::Enhanced);
        assert_eq!(loaded.bloom_intensity, 0.08);

        let hand_edited =
            br#"{"preset": "Low", "fidelity": "Reference", "zone_shadow_cast": true}"#;
        let loaded = parse_graphics(hand_edited).unwrap();
        assert_eq!(loaded.fidelity, FidelityMode::Enhanced);
        assert!(loaded.zone_shadow_cast);

        let current = GraphicsSettings::for_level(QualityPreset::High, FidelityMode::Reference);
        let loaded = parse_graphics(&serde_json::to_vec(&current).unwrap()).unwrap();
        assert_eq!(loaded, current);
    }

    /// The migration table of docs/lighting-and-shadow-model.md, on files without the
    /// lighting-rows mark.
    #[test]
    fn older_lighting_rows_load_with_the_same_picture() {
        use kuluu_render::DynamicLights as L;
        // (stored lamps, count, flicker, loaded lamps, count, flicker)
        for (mode, count, flicker, want_mode, want_count, want_flicker) in [
            ("Off", 2, Some(true), L::Vanilla, 2, false),
            ("Vanilla", 2, Some(true), L::Vanilla, 2, false),
            ("Enhanced", 3, Some(true), L::Enhanced, 3, true),
            ("Enhanced", 3, None, L::Enhanced, 3, true),
            ("Enhanced", 3, Some(false), L::Enhanced, 3, false),
            ("Enhanced", 0, Some(false), L::Vanilla, 2, false),
            ("Vanilla", 0, None, L::Vanilla, 2, false),
        ] {
            let mut file = serde_json::json!({
                "preset": "Custom",
                "fidelity": "Enhanced",
                "dynamic_lights": mode,
                "shadowed_lights": count,
            });
            if let Some(flicker) = flicker {
                file["light_flicker"] = flicker.into();
            }
            let loaded = parse_graphics(&serde_json::to_vec(&file).unwrap()).unwrap();
            assert_eq!(
                (
                    loaded.dynamic_lights,
                    loaded.shadowed_lights,
                    loaded.light_flicker
                ),
                (want_mode, want_count, want_flicker),
                "{file}"
            );
        }
    }

    #[test]
    fn a_file_without_the_lamp_glow_key_keeps_its_picture() {
        use kuluu_render::LampGlow;
        for (mode, want) in [
            ("Enhanced", LampGlow::Soft),
            ("Vanilla", LampGlow::Authored),
        ] {
            let file = serde_json::json!({
                "preset": "Custom",
                "fidelity": "Enhanced",
                "dynamic_lights": mode,
            });
            let loaded = parse_graphics(&serde_json::to_vec(&file).unwrap()).unwrap();
            assert_eq!(loaded.lamp_glow, want, "{mode}");
        }
        let chosen = br#"{"preset": "Custom", "fidelity": "Enhanced",
            "dynamic_lights": "Enhanced", "lamp_glow": "Authored"}"#;
        assert_eq!(
            parse_graphics(chosen).unwrap().lamp_glow,
            LampGlow::Authored
        );
    }

    #[test]
    fn a_saved_flicker_choice_is_kept_without_lamp_shadows() {
        let settings = GraphicsSettings {
            light_flicker: true,
            fidelity: kuluu_render::FidelityMode::Enhanced,
            ..default()
        };
        let parsed = parse_graphics(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(parsed.light_flicker);
    }

    #[test]
    fn default_path_uses_player_facing_dir() {
        let path = GraphicsStore::default_path().unwrap();
        assert!(
            path.ends_with("kuluu/graphics.json"),
            "got {}",
            path.display()
        );
    }

    #[test]
    fn load_missing_returns_none() {
        let store = GraphicsStore::new(tmp_path());
        assert!(store.load().unwrap().is_none());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let store = GraphicsStore::new(tmp_path());
        let mut settings = GraphicsSettings::for_preset(QualityPreset::Low);

        settings.cycle(GraphicsField::BloomIntensity, 1);
        assert_eq!(settings.preset, QualityPreset::Custom);

        store.save(&stored(&settings)).unwrap();
        let loaded = store.load().unwrap().expect("present after save").graphics;
        assert_eq!(loaded, settings);
        std::fs::remove_file(store.path()).ok();
    }

    #[test]
    fn save_and_load_preset_only() {
        let store = GraphicsStore::new(tmp_path());
        let settings = GraphicsSettings::for_preset(QualityPreset::Ultra);
        store.save(&stored(&settings)).unwrap();
        let loaded = store.load().unwrap().unwrap().graphics;
        assert_eq!(loaded.preset, QualityPreset::Ultra);
        std::fs::remove_file(store.path()).ok();
    }

    /// One malformed field must default just that field — not reset the whole
    /// store (which persist would then overwrite, destroying valid settings) —
    /// and an out-of-range ui_scale must clamp into the menu slot range.
    #[test]
    fn load_salvages_one_bad_field_and_clamps_ui_scale() {
        let store = GraphicsStore::new(tmp_path());
        std::fs::write(
            store.path(),
            br#"{"preset": "Low", "ui_scale": 100, "vsync": "yes"}"#,
        )
        .unwrap();
        let loaded = store.load().unwrap().expect("present");
        assert_eq!(
            loaded.graphics.preset,
            QualityPreset::Low,
            "valid field survives a bad neighbour"
        );
        assert_eq!(
            loaded.graphics.vsync,
            GraphicsSettings::default().vsync,
            "malformed vsync falls back to default"
        );
        assert_eq!(
            loaded.hud.ui_scale, 2.0,
            "ui_scale clamps into the menu slot range"
        );
    }

    /// The Enhanced radar is an opt-in the player must not have to re-pick
    /// every launch, and a file predating the setting stays vanilla.
    #[test]
    fn minimap_radar_roundtrips_and_defaults_vanilla() {
        let store = GraphicsStore::new(tmp_path());
        let mut settings = HudSettings::default();
        settings.cycle(HudField::MinimapRadar, 1);
        assert_eq!(settings.minimap_radar, MinimapRadar::Enhanced);

        store.save(&stored_hud(settings)).unwrap();
        assert_eq!(
            store.load().unwrap().expect("present").hud.minimap_radar,
            MinimapRadar::Enhanced
        );

        std::fs::write(store.path(), br#"{"preset": "Low"}"#).unwrap();
        assert_eq!(
            store.load().unwrap().expect("present").hud.minimap_radar,
            MinimapRadar::Vanilla,
            "a pre-setting graphics.json keeps the retail default"
        );
        std::fs::remove_file(store.path()).ok();
    }

    /// A `NaN` ui_scale means a corrupt/failed write (our own save() can't
    /// emit one; serde_json rejects non-finite f32 on serialize), so the whole
    /// document is rejected: load returns Err, callers fall back to defaults.
    #[test]
    fn load_rejects_invalid_json_ui_scale() {
        let store = GraphicsStore::new(tmp_path());
        std::fs::write(store.path(), br#"{"ui_scale": NaN}"#).unwrap();
        assert!(store.load().is_err());
        let _ = std::fs::remove_file(store.path());
    }

    /// A settings write that changes nothing (a key a menu row ignores still marks the settings
    /// changed) leaves graphics.json alone; a real change is written.
    #[test]
    fn only_a_real_settings_change_is_written() {
        let store = GraphicsStore::new(tmp_path());
        let mut app = persisting_app(&store);
        app.update();
        assert!(store.path().exists(), "the first settings are written");

        std::fs::remove_file(store.path()).unwrap();
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .set_changed();
        app.update();
        assert!(
            !store.path().exists(),
            "a write that changed nothing rewrote graphics.json"
        );

        app.world_mut()
            .resource_mut::<HudSettings>()
            .cycle(HudField::MinimapRadar, 1);
        app.update();
        assert_eq!(
            store.load().unwrap().expect("written").hud.minimap_radar,
            MinimapRadar::Enhanced,
            "a real change is written"
        );
        std::fs::remove_file(store.path()).ok();
    }

    /// The baseline profile draws the unified log yet writes back the layout
    /// an Enhanced session saved.
    #[test]
    fn a_preserved_chat_layout_is_written_instead_of_the_live_one() {
        let store = GraphicsStore::new(tmp_path());
        let mut app = App::new();
        app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin)
            .insert_resource(GraphicsStateRes {
                store: store.clone(),
                preserved_chat_layout: Some(ChatLayout::Tabbed),
                stored_camera: default(),
            })
            .add_systems(Update, persist_graphics_on_change);
        app.update();
        assert_eq!(
            app.world().resource::<HudSettings>().chat_layout,
            ChatLayout::Unified
        );
        assert_eq!(
            store.load().unwrap().expect("written").hud.chat_layout,
            ChatLayout::Tabbed
        );
        std::fs::remove_file(store.path()).ok();
    }

    /// The baseline profile keeps the reference's Multi-window layouts, so a
    /// seeded or Config-picked one shows and is saved; only Tabbed is hidden.
    #[test]
    fn baseline_hides_only_the_tabbed_layout() {
        for layout in [
            ChatLayout::Unified,
            ChatLayout::Vertical,
            ChatLayout::SideBySide,
        ] {
            let mut live = layout;
            assert_eq!(hide_enhanced_chat_layout(&mut live), None);
            assert_eq!(live, layout);
        }
        let mut live = ChatLayout::Tabbed;
        assert_eq!(
            hide_enhanced_chat_layout(&mut live),
            Some(ChatLayout::Tabbed)
        );
        assert_eq!(live, ChatLayout::Unified);
    }

    #[test]
    fn a_layout_picked_over_the_hidden_one_is_saved() {
        let store = GraphicsStore::new(tmp_path());
        let mut app = App::new();
        app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin)
            .insert_resource(HudSettings {
                chat_layout: ChatLayout::Vertical,
                ..default()
            })
            .insert_resource(GraphicsStateRes {
                store: store.clone(),
                preserved_chat_layout: Some(ChatLayout::Tabbed),
                stored_camera: default(),
            })
            .add_systems(Update, persist_graphics_on_change);
        app.update();
        assert_eq!(
            store.load().unwrap().expect("written").hud.chat_layout,
            ChatLayout::Vertical
        );
        std::fs::remove_file(store.path()).ok();
    }
}
