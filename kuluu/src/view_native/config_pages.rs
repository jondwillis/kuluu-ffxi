//! Config pages on the host: page input, the binding of each field to the
//! plugin that consumes it, and the store for fields that no plugin owns yet.
//!
//! `hud::config_page` draws the page and holds its cursor model. This plugin
//! claims the keys while a page is open, so the shared menu input never sees
//! them. Each edit goes to the field's owner:
//!
//! | Field | Owner |
//! | --- | --- |
//! | Auto-target, Area Display, Target Expressions, Party Icon Display, Timer Display, Furniture Camera Collision | [`ClientOptions`] through [`OptionSwitchSet`] |
//! | Sound Effects Volume, Music Volume | [`ConfigStore`], per character, published into [`AudioMuteState`] |
//! | Windows > Timestamp | `SceneState::chat_timestamp`, shared with `/timestamp` |
//! | Windows > Multi-window | [`HudSettings::chat_layout`], shared with the graphics menu |
//! | Misc. 2 > Keyboard Size | The saved key preset ([`KeybindsStateRes`](crate::keybinds_store::KeybindsStateRes)), shared with `/keybinds preset` |
//! | Misc. 2 > Key Assignment windows and Default | The saved key tables in [`KeybindsStateRes`](crate::keybinds_store::KeybindsStateRes) ([`key_assignment`]) |
//! | Windows > Window Type, Window Effect | [`ConfigStore`], per character, published as [`WindowPattern`] |
//! | Misc. Icon Type | [`ConfigStore`], per character, published as [`IconPresentationStyle`] |
//! | Misc. 2 > Macro Palette Size, Position | [`ConfigStore`], per character, published as [`MacroPaletteLayout`] |
//! | Misc. Character Information, Misc. 3 Style Lock | Session requests ([`server_fields`]); Style Lock reads `StyleLockState` |
//! | Every other field | [`ConfigStore`], per character |
//! | Effects relation rows | [`ConfigStore`], per character, published as [`EffectFilter`] |
//! | Gameplay Gamma R, G, B | [`ConfigStore`], per character, published as [`SceneGamma`] |
//! | Chat Filters rows and the other Effects rows | [`ConfigStore`], per character |
//!
//! The Mouse/Cam. axis rows are stored and drive [`CameraAxes`]; Mouse Control
//! and Camera View are stored and drive [`MouseControl`] and [`CameraView`].
//! Screen Edge Panning drives the qualified camera policy. The
//! Inventory Sort and Type rows are stored and drive [`ItemAutoSort`]. Other
//! stored fields show, edit and persist, but nothing consumes them yet; each
//! has a follow-up Bead under kuluu-next-vxne. Omitting this plugin leaves
//! the Config category rows and the Key Assignment buttons inert.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::audio::AudioMuteState;
use kuluu_render::camera::{AxisSense, CameraAxes, CameraView};
use kuluu_render::effect_filter::EffectFilter;
use kuluu_render::hud::catalogue_menu::IconPresentationStyle;
use kuluu_render::hud::config_page::system_level_follow;
use kuluu_render::hud::config_page::{
    open_page, ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageCursors, ConfigPageId,
    ConfigPagePresenterPlugin, ConfigPagePresenterSet, ListPageCursors, PageKey, PageOutcome,
};
use kuluu_render::hud::config_page::{ConfigFieldValuesExt, ConfigKeyExt, ConfigPageIdExt};
use kuluu_render::hud::config_page::{ConfigPagePointer, ConfigPagePointerSet};
use kuluu_render::hud::config_submenu::{line_limit_follow, CHAT_TIMESTAMP, MULTI_WINDOW};
use kuluu_render::hud::item_detail::{ItemAutoSort, ItemSortType};
use kuluu_render::hud::macro_bar::{MacroPaletteLayout, MacroPalettePosition, MacroPaletteSize};
use kuluu_render::hud::window_pattern::{WindowPattern, WindowType};
use kuluu_render::hud_settings::HudSettings;
use kuluu_render::input_mode::InputMode;
use kuluu_render::mouse::MouseControl;
use kuluu_render::scene_gamma::SceneGamma;
use kuluu_render::snapshot::SceneState;
use kuluu_render::{Action, Bindings};

use crate::config_store::ConfigStore;
use crate::deferred_write::DeferredWrite;

use super::client_options::{
    ChatFilterSwitched, ClientOptions, OptionConsumers, OptionSwitchSet, Switch,
};
use super::config_submenus::{
    multi_window_layout, multi_window_value, timestamp_from_value, timestamp_value,
};
use super::input::handle_input_system;
use super::text_input::{text_input_system, KeyEventStreams, WorldKeyClaims};
use super::{AppPhase, DatRootRes};

mod character_models;
mod clipping_plane;
mod key_assignment;
mod keyboard_size;
mod language_filter;
mod server_fields;
mod term_filter;
pub(super) use character_models::CHARACTER_MODELS;
pub(super) use clipping_plane::CLIPPING_PLANE;

use key_assignment::KeyAssignOwner;
use keyboard_size::KeyboardOwner;

/// Volume sliders have 100 levels; the gain is the level over 100.
const VOLUME_LEVELS: f32 = 100.0;

pub struct ConfigPagesPlugin;

impl Plugin for ConfigPagesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ConfigPagePresenterPlugin::new(OnEnter(AppPhase::InGame)))
            .add_message::<ConfigFieldEdited>()
            .add_message::<OptionSwitchSet>()
            .add_message::<ChatFilterSwitched>()
            .add_plugins(term_filter::TermFilterPlugin::default())
            .add_plugins(language_filter::ChatLanguageFilterPlugin)
            .init_resource::<ClientOptions>()
            .init_resource::<AudioMuteState>()
            .init_resource::<MacroPaletteLayout>()
            .init_resource::<WindowPattern>()
            .init_resource::<IconPresentationStyle>()
            .init_resource::<EffectFilter>()
            .init_resource::<kuluu_render::chat_filter::ChatFilterPolicy>()
            .insert_resource(ConfigStoreRes::load_or_default())
            .add_systems(OnExit(AppPhase::InGame), leave_character)
            .add_systems(
                Update,
                apply_audio_volumes
                    .after(sync_config_store)
                    .before(publish_config_values)
                    .run_if(in_state(AppPhase::InGame)),
            )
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
                    apply_macro_palette_layout,
                    apply_window_pattern,
                    apply_icon_presentation_style,
                    apply_effect_filter,
                    server_fields::dispatch_character_information,
                    server_fields::follow_server_chat_filter_words,
                    server_fields::dispatch_chat_filters,
                    server_fields::dispatch_filter_switches,
                    server_fields::dispatch_style_lock,
                    key_assignment::publish_key_tables,
                    publish_config_values,
                    apply_scene_gamma,
                    apply_camera_axes,
                    apply_mouse_cam_modes,
                    clipping_plane::apply_clipping_plane,
                    character_models::apply_character_models,
                    apply_item_auto_sort,
                )
                    .chain()
                    .before(ConfigPagePresenterSet)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(
                Update,
                config_page_pointer_system
                    .after(ConfigPagePointerSet)
                    .before(apply_config_edits)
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
    lists: ResMut<'w, ListPageCursors>,
    values: ResMut<'w, ConfigFieldValues>,
    key_assign: KeyAssignOwner<'w>,
}

impl PageInput<'_> {
    fn grabbed(&self) -> bool {
        open_page(&self.mode).is_some_and(|page| self.cursors.get(page).grabbed)
    }

    fn press(&mut self, key: PageKey, edits: &mut MessageWriter<ConfigFieldEdited>) {
        let Some(page) = open_page(&self.mode) else {
            return;
        };
        let outcome = match page.list() {
            Some(list) => {
                let rows = self.lists.page_rows();
                self.lists
                    .get_mut(page)
                    .press_rows(list, &self.values, key, rows)
            }
            None => self
                .cursors
                .get_mut(page)
                .press(page.page(), &self.values, key),
        };
        match outcome {
            PageOutcome::Stay => {}
            PageOutcome::Action(action) if action.key == KEY_ASSIGNMENT => {
                self.key_assign.open(action.value);
            }
            PageOutcome::Action(action) => {
                tracing::debug!(?action, "Config: action button has no owner yet");
            }
            PageOutcome::Edit(edit) => {
                // Later keys this frame see the new level.
                self.values.set(edit.key, edit.value);
                edits.write(edit);
                if let Some(pushed) = line_limit_follow(edit.key, &self.values) {
                    self.values.set(pushed.key, pushed.value);
                    edits.write(pushed);
                }
                for pushed in system_level_follow(edit.key, &self.values) {
                    self.values.set(pushed.key, pushed.value);
                    edits.write(pushed);
                }
            }
            PageOutcome::Close => {
                if let InputMode::Menu(stack) = &mut *self.mode {
                    stack.pop();
                }
            }
        }
    }
}

/// Applies the pointer to the open field page through the same cursor and
/// keys as the keyboard: a release on a choice applies it, and one on a slider track grabs
/// the slider without moving its level. While a slider is grabbed, any release lets it go
/// (docs/charts/input-window-pointer.md#config-sliders-and-macro-windows).
fn config_page_pointer_system(
    mut pointers: MessageReader<ConfigPagePointer>,
    mut page: PageInput,
    mut edits: MessageWriter<ConfigFieldEdited>,
) {
    for pointer in pointers.read() {
        let Some(open) = open_page(&page.mode) else {
            continue;
        };
        if open.list().is_some() || page.key_assign.is_open() {
            continue;
        }
        let cursor = page.cursors.get_mut(open);
        if cursor.grabbed {
            page.press(PageKey::Confirm, &mut edits);
            continue;
        }
        match *pointer {
            ConfigPagePointer::Choose { field, option } => {
                (cursor.field, cursor.option, cursor.grabbed) = (field, option, false);
                page.press(PageKey::Confirm, &mut edits);
            }
            ConfigPagePointer::Grab { field } => {
                (cursor.field, cursor.option, cursor.grabbed) = (field, 0, true);
            }
        }
    }
}

/// Owns every key while a page is open. A held Left or Right steps a grabbed
/// slider at its own reference rate; other held keys repeat as
/// [`MenuKeyRepeatPlugin`](super::text_input::MenuKeyRepeatPlugin) sends them.
fn config_page_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    held: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut page: PageInput,
    mut claims: ResMut<WorldKeyClaims>,
    mut edits: MessageWriter<ConfigFieldEdited>,
    mut hold: Local<Option<SliderHold>>,
    mut was_open: Local<bool>,
) {
    let now = time.elapsed();
    // The Enter that opened the page is still in this frame's key stream.
    // The reference did not act on it.
    let just_opened = open_page(&page.mode).is_some() && !std::mem::replace(&mut *was_open, true);
    if open_page(&page.mode).is_none() {
        *was_open = false;
    }
    let pad: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let presses: Vec<_> = events
        .keyboard
        .read()
        .chain(pad.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| (ev.logical_key.clone(), ev.key_code, ev.repeat))
        .collect();
    let presses = if just_opened { Vec::new() } else { presses };
    for (key, key_code, repeat) in presses {
        if open_page(&page.mode).is_none() {
            *hold = None;
            return;
        }
        claims.claim(&key);
        let nav = page_key(&bindings, &key);
        if page.key_assign.is_open() {
            // A held key assigns once; held Up and Down keep scrolling.
            if !repeat || matches!(nav, Some(PageKey::Up | PageKey::Down)) {
                page.key_assign.press(key_code, nav);
            }
            *hold = None;
            continue;
        }
        let Some(page_key) = nav else {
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
    mut store: ResMut<ConfigStoreRes>,
    mut scene: ResMut<SceneState>,
    mut hud: Option<ResMut<HudSettings>>,
    mut keyboard: KeyboardOwner,
) {
    for edit in edits.read() {
        if edit.key == term_filter::TERM_FILTER {
            continue;
        }
        if let Some(switch) = switch_for(edit.key) {
            switches.write(OptionSwitchSet {
                switch,
                value: edit.value != 0,
            });
            continue;
        }
        match edit.key {
            CHAT_TIMESTAMP => scene.chat_timestamp = timestamp_from_value(edit.value),
            // Only an edit writes the layout, so Tabbed survives until the
            // player picks a Multi-window option.
            MULTI_WINDOW => {
                if let Some(hud) = hud.as_mut() {
                    let layout = multi_window_layout(edit.value);
                    if hud.chat_layout != layout {
                        hud.chat_layout = layout;
                    }
                }
            }
            ConfigKey::KEYBOARD_SIZE => keyboard.apply(edit.value),
            key => {
                store.values.insert(key, edit.value);
            }
        }
    }
}

/// Publishes the character's stored volumes to the audio player. A character
/// with no stored level plays at full volume.
pub(super) fn apply_audio_volumes(store: Res<ConfigStoreRes>, mut audio: ResMut<AudioMuteState>) {
    let gain = |key: ConfigKey| {
        f32::from(store.values.get(&key).copied().unwrap_or(key.initial())) / VOLUME_LEVELS
    };
    let (music, effects) = (
        gain(ConfigKey::MUSIC_VOLUME),
        gain(ConfigKey::EFFECTS_VOLUME),
    );
    if (audio.music, audio.effects) != (music, effects) {
        (audio.music, audio.effects) = (music, effects);
    }
}

/// Drops the character's values when the player leaves the world, so that no
/// screen before the next load plays at their volumes.
fn leave_character(mut store: ResMut<ConfigStoreRes>, mut audio: ResMut<AudioMuteState>) {
    store.forget_loaded();
    let fresh = AudioMuteState::default();
    (audio.music, audio.effects) = (fresh.music, fresh.effects);
}

const KEY_ASSIGNMENT: ConfigKey = ConfigKey::new("key_assignment");

const MACRO_PALETTE_SIZE: ConfigKey = ConfigKey::new("macro_palette_size");
const MACRO_PALETTE_POSITION: ConfigKey = ConfigKey::new("macro_palette_position");

/// Publishes the stored palette choices for the macro bar. A character with
/// no stored entry gets the observed Full Dynamic default.
pub(super) fn apply_macro_palette_layout(
    store: Res<ConfigStoreRes>,
    mut layout: ResMut<MacroPaletteLayout>,
) {
    let value = |key: ConfigKey| store.values.get(&key).copied().unwrap_or(key.initial());
    let next = MacroPaletteLayout {
        size: match value(MACRO_PALETTE_SIZE) {
            1 => MacroPaletteSize::Compact,
            _ => MacroPaletteSize::Full,
        },
        position: match value(MACRO_PALETTE_POSITION) {
            1 => MacroPalettePosition::Static,
            _ => MacroPalettePosition::Dynamic,
        },
    };
    if *layout != next {
        *layout = next;
    }
}

/// Publishes the Effects relation rows (rows 2 to 17, source-major) to the
/// effect scheduler. Row 1 (All effects during battle) scopes them to battle.
/// Row 18 (Screen shaking) publishes as the shake suppression flag.
pub(super) fn apply_effect_filter(store: Res<ConfigStoreRes>, mut filter: ResMut<EffectFilter>) {
    let Some(page) = ConfigPageId::Effects.list() else {
        return;
    };
    let relations = page
        .rows
        .iter()
        .skip(1)
        .take(16)
        .enumerate()
        .filter(|(_, row)| store.values.get(&row.key).copied().unwrap_or(row.initial) != 0)
        .fold(0u16, |bits, (i, _)| bits | 1 << i);
    let battle_only = page
        .rows
        .first()
        .is_some_and(|row| store.values.get(&row.key).copied().unwrap_or(row.initial) != 0);
    let screen_shaking_suppressed = page
        .rows
        .get(17)
        .is_some_and(|row| store.values.get(&row.key).copied().unwrap_or(row.initial) != 0);
    let next = EffectFilter::from_relations(relations)
        .battle_only(battle_only)
        .screen_shaking_suppressed(screen_shaking_suppressed);
    if *filter != next {
        *filter = next;
    }
}

const WINDOW_TYPE: ConfigKey = ConfigKey::new("window_type");
const WINDOW_EFFECT: ConfigKey = ConfigKey::new("window_effect");

/// Publishes the stored Window Type and Window Effect for the window chrome.
/// A character with no stored entry gets type 1 with the effect on.
pub(super) fn apply_window_pattern(store: Res<ConfigStoreRes>, mut pattern: ResMut<WindowPattern>) {
    let value = |key: ConfigKey| store.values.get(&key).copied().unwrap_or(key.initial());
    let next = WindowPattern {
        kind: WindowType::from_stored(u32::from(value(WINDOW_TYPE))),
        effect: value(WINDOW_EFFECT) != 0,
    };
    if *pattern != next {
        *pattern = next;
    }
}

const ICON_TYPE: ConfigKey = ConfigKey::new("icon_type");

/// Publishes the stored Icon Type for the Magic and Abilities list icons.
/// A character with no stored entry gets type 2, the default.
pub(super) fn apply_icon_presentation_style(
    store: Res<ConfigStoreRes>,
    mut style: ResMut<IconPresentationStyle>,
) {
    let value = store
        .values
        .get(&ICON_TYPE)
        .copied()
        .unwrap_or(ICON_TYPE.initial());
    let next = if value == 0 {
        IconPresentationStyle::TypeOne
    } else {
        IconPresentationStyle::TypeTwo
    };
    if *style != next {
        *style = next;
    }
}

/// The option switch that owns a key. ON rows store ON as 1.
fn switch_for(key: ConfigKey) -> Option<Switch> {
    Some(match key {
        ConfigKey::AUTO_TARGET => Switch::AutoTarget,
        AREA_DISPLAY => Switch::AreaEffect,
        TARGET_EXPRESSIONS => Switch::TargetEffects,
        PARTY_ICON_DISPLAY => Switch::PartyStatusIcons,
        TIMER_DISPLAY => Switch::StatusTimers,
        FURNITURE_CAMERA_COLLISION => Switch::FurnishingCameraCollision,
        _ => return None,
    })
}

const AREA_DISPLAY: ConfigKey = ConfigKey::new("area_display");
const TARGET_EXPRESSIONS: ConfigKey = ConfigKey::new("target_expressions");
const PARTY_ICON_DISPLAY: ConfigKey = ConfigKey::new("party_icon_display");
const TIMER_DISPLAY: ConfigKey = ConfigKey::new("timer_display");
const FURNITURE_CAMERA_COLLISION: ConfigKey = ConfigKey::new("furniture_camera_collision");

/// The Mouse/Cam. axis rows, in [`CameraAxes`] field order. Inverted is 1.
const AXIS_KEYS: [ConfigKey; 4] = [
    ConfigKey::new("third_person_x_axis"),
    ConfigKey::new("third_person_y_axis"),
    ConfigKey::new("first_person_x_axis"),
    ConfigKey::new("first_person_y_axis"),
];

/// Writes the stored axis rows into [`CameraAxes`], which the camera input
/// reads.
fn apply_camera_axes(
    values: Res<ConfigFieldValues>,
    axes: Option<ResMut<CameraAxes>>,
    mut commands: Commands,
) {
    let sense = |key: ConfigKey| {
        if values.get(key) == 1 {
            AxisSense::Inverted
        } else {
            AxisSense::Normal
        }
    };
    let want = CameraAxes {
        third_person_x: sense(AXIS_KEYS[0]),
        third_person_y: sense(AXIS_KEYS[1]),
        first_person_x: sense(AXIS_KEYS[2]),
        first_person_y: sense(AXIS_KEYS[3]),
    };
    match axes {
        Some(mut axes) => {
            if *axes != want {
                *axes = want;
            }
        }
        None => commands.insert_resource(want),
    }
}

const GAMMA_KEYS: [ConfigKey; 3] = [
    ConfigKey::GAMMA_RED,
    ConfigKey::GAMMA_GREEN,
    ConfigKey::GAMMA_BLUE,
];

/// Writes the stored Gamma R, G and B rows into [`SceneGamma`], which the
/// scene render pass reads.
fn apply_scene_gamma(
    values: Res<ConfigFieldValues>,
    gamma: Option<ResMut<SceneGamma>>,
    mut commands: Commands,
) {
    let want = SceneGamma {
        red: values.get(GAMMA_KEYS[0]),
        green: values.get(GAMMA_KEYS[1]),
        blue: values.get(GAMMA_KEYS[2]),
    };
    match gamma {
        Some(mut gamma) => {
            if *gamma != want {
                *gamma = want;
            }
        }
        None => commands.insert_resource(want),
    }
}

const MOUSE_CONTROL: ConfigKey = ConfigKey::new("mouse_control");
const CAMERA_VIEW: ConfigKey = ConfigKey::new("camera_view");
const KEYBOARD_SIZE_COMPACT_2: u16 = 2;

/// Publishes committed mouse, camera-view, screen-edge and button-role choices to their existing
/// input owners. The effective Keyboard Size Compact 2 suppresses screen-edge input and gives the
/// middle button the walk.
pub(super) fn apply_mouse_cam_modes(
    values: Res<ConfigFieldValues>,
    control: Option<ResMut<MouseControl>>,
    view: Option<ResMut<CameraView>>,
    edge: Option<ResMut<kuluu_render::mouse::ScreenEdgePanning>>,
    roles: Option<ResMut<kuluu_render::mouse::MouseButtonRoles>>,
    keybinds: Option<Res<crate::keybinds_store::KeybindsStateRes>>,
    mut commands: Commands,
) {
    let want_control = match values.get(MOUSE_CONTROL) {
        1 => MouseControl::Type2,
        _ => MouseControl::Type1,
    };
    let want_view = match values.get(CAMERA_VIEW) {
        1 => CameraView::ChaseCam,
        _ => CameraView::Normal,
    };
    // Custom derives from Compact 2 bindings, so it suppresses unless the
    // Config Keyboard Size field says otherwise.
    let effective_keyboard_size = if values.is_set(ConfigKey::KEYBOARD_SIZE) {
        values.get(ConfigKey::KEYBOARD_SIZE)
    } else {
        keybinds
            .as_deref()
            .map(|state| keyboard_size::value_for(state.persisted.preset))
            .unwrap_or(KEYBOARD_SIZE_COMPACT_2)
    };
    let want_edge = kuluu_render::mouse::ScreenEdgePanning {
        enabled: values.get(ConfigKey::new("screen_edge_panning")) == 1,
        suppressed: effective_keyboard_size == KEYBOARD_SIZE_COMPACT_2,
    };
    let want_roles = if effective_keyboard_size == KEYBOARD_SIZE_COMPACT_2 {
        kuluu_render::mouse::MouseButtonRoles::MiddleWalks
    } else {
        kuluu_render::mouse::MouseButtonRoles::LeftWalks
    };
    match roles {
        Some(mut roles) => {
            if *roles != want_roles {
                *roles = want_roles;
            }
        }
        None => commands.insert_resource(want_roles),
    }
    match edge {
        Some(mut edge) => {
            if *edge != want_edge {
                *edge = want_edge;
            }
        }
        None => commands.insert_resource(want_edge),
    }
    match control {
        Some(mut control) => {
            if *control != want_control {
                *control = want_control;
            }
        }
        None => commands.insert_resource(want_control),
    }
    match view {
        Some(mut view) => {
            if *view != want_view {
                *view = want_view;
            }
        }
        None => commands.insert_resource(want_view),
    }
}

/// Writes the stored Inventory rows into [`ItemAutoSort`], which the Items
/// plugin reads when an item arrives. Type 2 is the second option.
pub(super) fn apply_item_auto_sort(
    values: Res<ConfigFieldValues>,
    auto_sort: Option<ResMut<ItemAutoSort>>,
    mut commands: Commands,
) {
    let want = ItemAutoSort {
        enabled: values.get(ConfigKey::INVENTORY_SORT) == 1,
        kind: if values.get(ConfigKey::INVENTORY_SORT_TYPE) == 1 {
            ItemSortType::Two
        } else {
            ItemSortType::One
        },
    };
    match auto_sort {
        Some(mut auto_sort) => {
            if *auto_sort != want {
                *auto_sort = want;
            }
        }
        None => commands.insert_resource(want),
    }
}

/// Writes every key's current value from its owner, before the page draws.
pub(super) fn publish_config_values(
    options: Res<ClientOptions>,
    // This reads the scene state: the switch consumers hold it mutably.
    mut owners: ParamSet<(OptionConsumers, Res<SceneState>)>,
    store: Res<ConfigStoreRes>,
    mut values: ResMut<ConfigFieldValues>,
    hud: Option<Res<HudSettings>>,
    keybinds: Option<Res<crate::keybinds_store::KeybindsStateRes>>,
    style_lock: Option<Res<super::style_lock::StyleLockState>>,
) {
    let style_lock = server_fields::style_lock_value(style_lock.as_deref());
    let keyboard = keyboard_size::shown(keybinds.as_deref());
    let switches: BTreeMap<ConfigKey, bool> = {
        let mut consumers = owners.p0();
        ConfigKey::all()
            .filter_map(|key| Some((key, consumers.switch(&options, switch_for(key)?))))
            .collect()
    };
    let timestamp = owners.p1().chat_timestamp;
    for key in ConfigKey::all() {
        let value = match key {
            key if switches.contains_key(&key) => u16::from(switches[&key]),
            CHAT_TIMESTAMP => timestamp_value(timestamp),
            MULTI_WINDOW => {
                multi_window_value(hud.as_ref().map(|hud| hud.chat_layout).unwrap_or_default())
            }
            ConfigKey::KEYBOARD_SIZE => keyboard.unwrap_or(key.initial()),
            clipping_plane::CLIPPING_PLANE => {
                clipping_plane::shown(store.values.get(&key).copied())
            }
            server_fields::STYLE_LOCK if style_lock.is_some() => style_lock.unwrap_or_default(),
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
    /// Client-wide values of an older build. A stored character without its
    /// own takes them. A character with nothing stored is new or was reset, so
    /// it gets the initial values, stored so that it never takes these later.
    inherited: BTreeMap<ConfigKey, u16>,
    /// The character and values that the persistence member has still to write.
    pending: Option<(u32, BTreeMap<ConfigKey, u16>)>,
}

impl ConfigStoreRes {
    pub fn new(store: Option<ConfigStore>) -> Self {
        Self {
            store,
            loaded: StoreLoad::Idle,
            values: BTreeMap::new(),
            saved: BTreeMap::new(),
            inherited: BTreeMap::new(),
            pending: None,
        }
    }

    pub(super) fn inheriting(mut self, inherited: BTreeMap<ConfigKey, u16>) -> Self {
        self.inherited = inherited;
        self
    }

    /// Drops the cached values so the next login reads the file again, after
    /// the launcher replaced or removed the character's stored settings.
    pub(crate) fn forget_loaded(&mut self) {
        self.loaded = StoreLoad::Idle;
        self.values.clear();
        self.saved.clear();
        self.pending = None;
    }

    /// No config dir: the values stay session-only.
    fn load_or_default() -> Self {
        match ConfigStore::default_path() {
            Ok(path) => Self::new(Some(ConfigStore::new(path))).inheriting(
                crate::audio_store::AudioStore::default_path()
                    .map(|path| crate::audio_store::AudioStore::new(path).legacy_volumes())
                    .unwrap_or_default(),
            ),
            Err(e) => {
                tracing::warn!(error = %e, "Config: no config dir; values will not persist");
                Self::new(None)
            }
        }
    }
}

impl DeferredWrite for ConfigStoreRes {
    fn write_pending(&mut self) {
        let (Some((id, values)), Some(store)) = (self.pending.take(), self.store.as_ref()) else {
            return;
        };
        if let Err(e) = store.save_for(id, &values) {
            tracing::warn!(path = %store.path().display(), error = %e, "Config: save failed");
        }
    }
}

/// Loads the character's values on login or switch, then records each change for writing.
pub(super) fn sync_config_store(
    scene: Res<SceneState>,
    mut res: ResMut<ConfigStoreRes>,
    mut received_filters: Local<Option<(u32, u64, [u32; 2], Option<u32>)>>,
    mut map: Option<ResMut<kuluu_render::hud::map_screen::MapScreenState>>,
    mode: Option<Res<InputMode>>,
    mut area_view: Option<ResMut<kuluu_render::hud::player_search::AreaListView>>,
) {
    use crate::config_store::{MAP_ZOOM, SEARCH_AREA_ZONES};
    use kuluu_render::hud::map_screen::{map_open, MapZoom};
    use kuluu_render::hud::player_search::AreaListView;
    let Some(id) = scene.snapshot.self_char_id else {
        *received_filters = None;
        return;
    };
    let current = match res.loaded {
        StoreLoad::Idle => None,
        StoreLoad::Loaded(c) | StoreLoad::Failed(c) => Some(c),
    };
    if current != Some(id) {
        let loaded = match &res.store {
            Some(store) => store
                .load_entry(id)
                .map_err(|e| (store.path().to_owned(), e)),
            None => Ok(None),
        };
        let nothing_stored = matches!(loaded, Ok(None));
        match loaded {
            Ok(values) => {
                let values = values.unwrap_or_default();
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
        let inherited = res.inherited.clone();
        for (key, old) in inherited {
            let value = if nothing_stored { key.initial() } else { old };
            res.values.entry(key).or_insert(value);
        }
        if let Some(map) = map.as_deref_mut() {
            let zoom = res
                .values
                .get(&MAP_ZOOM)
                .copied()
                .map(MapZoom::from_thousandths)
                .unwrap_or_default();
            if let Some(ordinary) = &mut map.zoom_before_event {
                *ordinary = zoom;
            } else {
                map.zoom = zoom;
            }
        }
        if let Some(area_view) = area_view.as_deref_mut() {
            *area_view = match res.values.get(&SEARCH_AREA_ZONES) {
                Some(1) => AreaListView::Zones,
                _ => AreaListView::Regions,
            };
        }
        *received_filters = None;
    }
    let server_filters = scene.snapshot.chat_filter_words.map(|words| {
        (
            id,
            scene.snapshot.zone_generation,
            words,
            scene.snapshot.config_word,
        )
    });
    if *received_filters != server_filters {
        if let Some((_, _, words, config)) = server_filters {
            server_fields::restore_chat_filters(&mut res.values, words, config);
        }
        *received_filters = server_filters;
    }
    if current != Some(id) {
        return;
    }
    // The reference saves the player's magnification when the ordinary map closes.
    if let Some(map) = map.filter(|map| !map.event_view && mode.is_some_and(|m| !map_open(&m))) {
        let value = map.zoom.thousandths();
        if value
            != res
                .values
                .get(&MAP_ZOOM)
                .copied()
                .unwrap_or_else(|| MapZoom::default().thousandths())
        {
            res.values.insert(MAP_ZOOM, value);
        }
    }
    if let Some(area_view) = area_view {
        let value = u16::from(*area_view == AreaListView::Zones);
        if value != res.values.get(&SEARCH_AREA_ZONES).copied().unwrap_or(0) {
            res.values.insert(SEARCH_AREA_ZONES, value);
        }
    }
    if res.loaded != StoreLoad::Loaded(id) || res.values == res.saved {
        return;
    }
    res.saved = res.values.clone();
    res.pending = Some((id, res.values.clone()));
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod screen_edge_bridge_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::mouse::{MouseButtonRoles, ScreenEdgePanning};

    #[test]
    fn config_pointer_and_first_person_owners_compose_with_late_native_input() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_state(AppPhase::InGame)
            .add_plugins((
                kuluu_render::mouse::MousePlugin,
                kuluu_render::first_person_aim::FirstPersonAimPlugin,
                kuluu_render::hud::menu_navigation::MenuNavigationPlugin,
                ConfigPagesPlugin,
            ))
            .insert_resource(ConfigStoreRes::new(None))
            .add_systems(
                Update,
                kuluu_render::chase_camera_system
                    .in_set(kuluu_render::ActorPresentationSet::Camera),
            )
            .add_systems(
                Update,
                (handle_input_system, text_input_system)
                    .chain()
                    .after(kuluu_render::chase_camera_system),
            );
        app.finish();
        app.cleanup();
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule
                .initialize(world)
                .expect("Config, pointer, aim and late native input must have an acyclic schedule");
        });
    }

    #[test]
    fn committed_setting_and_keyboard_size_drive_edge_policy_without_changing_other_owners() {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>()
            .add_systems(Update, apply_mouse_cam_modes);
        let store = crate::keybinds_store::KeybindsStore::new(std::path::PathBuf::from(
            "unused-edge-policy-test",
        ));
        app.insert_resource(crate::keybinds_store::KeybindsStateRes {
            store,
            persisted: crate::keybinds_store::PersistedKeybinds::from_preset(
                kuluu_render::Preset::Standard,
            ),
        });
        let key = ConfigKey::new("screen_edge_panning");
        let field = ConfigPageId::MouseCam
            .page()
            .fields()
            .find(|field| field.key == key)
            .expect("Mouse/Cam screen-edge field");
        let kuluu_render::hud::config_page::ConfigControl::Choice { options, .. } = field.control
        else {
            panic!("Screen Edge Panning must expose ON/OFF choices");
        };
        let value = |label| {
            options
                .iter()
                .find(|option| option.label == label)
                .expect("visible ON/OFF choice")
                .value
        };
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(key, value("OFF"));
        app.update();
        assert!(!app.world().resource::<ScreenEdgePanning>().enabled);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(key, value("ON"));
        app.update();
        assert_eq!(
            *app.world().resource::<ScreenEdgePanning>(),
            ScreenEdgePanning {
                enabled: true,
                suppressed: false
            }
        );
        for (preset, suppressed) in [
            (kuluu_render::Preset::Compact1, false),
            (kuluu_render::Preset::Compact2, true),
            (kuluu_render::Preset::Custom, true),
        ] {
            app.world_mut()
                .resource_mut::<crate::keybinds_store::KeybindsStateRes>()
                .persisted
                .preset = preset;
            app.update();
            assert_eq!(
                app.world().resource::<ScreenEdgePanning>().suppressed,
                suppressed,
                "{preset:?}"
            );
        }
        // Type 2 and Chase Cam do not suppress edge panning.
        app.world_mut()
            .resource_mut::<crate::keybinds_store::KeybindsStateRes>()
            .persisted
            .preset = kuluu_render::Preset::Standard;
        for (control, view) in [(1, 0), (0, 1), (1, 1)] {
            {
                let mut values = app.world_mut().resource_mut::<ConfigFieldValues>();
                values.set(MOUSE_CONTROL, control);
                values.set(CAMERA_VIEW, view);
            }
            app.update();
            assert!(!app.world().resource::<ScreenEdgePanning>().suppressed);
            assert_eq!(
                *app.world().resource::<MouseControl>(),
                if control == 1 {
                    MouseControl::Type2
                } else {
                    MouseControl::Type1
                }
            );
            assert_eq!(
                *app.world().resource::<CameraView>(),
                if view == 1 {
                    CameraView::ChaseCam
                } else {
                    CameraView::Normal
                }
            );
        }
        {
            let mut values = app.world_mut().resource_mut::<ConfigFieldValues>();
            values.set(MOUSE_CONTROL, 0);
            values.set(CAMERA_VIEW, 0);
        }
        app.update();
        assert_eq!(*app.world().resource::<MouseControl>(), MouseControl::Type1);
        assert_eq!(*app.world().resource::<CameraView>(), CameraView::Normal);
        // Custom suppresses unless the Config Keyboard Size field says otherwise.
        app.world_mut()
            .resource_mut::<crate::keybinds_store::KeybindsStateRes>()
            .persisted
            .preset = kuluu_render::Preset::Custom;
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::KEYBOARD_SIZE, 0);
        app.update();
        assert!(!app.world().resource::<ScreenEdgePanning>().suppressed);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::KEYBOARD_SIZE, 2);
        app.update();
        assert!(app.world().resource::<ScreenEdgePanning>().suppressed);
        // Without a keybind store the Config Keyboard Size field decides.
        app.world_mut()
            .remove_resource::<crate::keybinds_store::KeybindsStateRes>();
        app.update();
        assert!(app.world().resource::<ScreenEdgePanning>().suppressed);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::KEYBOARD_SIZE, 1);
        app.update();
        assert!(!app.world().resource::<ScreenEdgePanning>().suppressed);
        for (size, roles) in [
            (0, MouseButtonRoles::LeftWalks),
            (1, MouseButtonRoles::LeftWalks),
            (2, MouseButtonRoles::MiddleWalks),
        ] {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(ConfigKey::KEYBOARD_SIZE, size);
            app.update();
            assert_eq!(*app.world().resource::<MouseButtonRoles>(), roles);
        }
    }

    fn edge_integration_app(preset: kuluu_render::Preset) -> App {
        use bevy::window::{CursorOptions, PrimaryWindow};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_state(AppPhase::InGame)
            .add_plugins((
                kuluu_render::mouse::MousePlugin,
                kuluu_render::first_person_aim::FirstPersonAimPlugin,
                ConfigPagesPlugin,
            ))
            .insert_resource(ConfigStoreRes::new(None))
            .init_resource::<ConfigFieldValues>()
            .init_resource::<SceneState>()
            .init_resource::<kuluu_render::input_mode::InputMode>()
            .insert_resource(kuluu_render::camera::CameraAxes::default())
            .insert_resource(ScreenEdgePanning::default());
        let store = crate::keybinds_store::KeybindsStore::new(std::path::PathBuf::from(
            "unused-edge-integration-test",
        ));
        app.insert_resource(crate::keybinds_store::KeybindsStateRes {
            store,
            persisted: crate::keybinds_store::PersistedKeybinds::from_preset(preset),
        });
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::new("screen_edge_panning"), 1);
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = kuluu_snapshot::Stage::InZone;
            state.snapshot.self_char_id = Some(18);
        }
        app.world_mut().spawn((
            Window {
                focused: true,
                resolution: bevy::window::WindowResolution::new(1280, 720),
                ..default()
            },
            PrimaryWindow,
            CursorOptions::default(),
        ));
        app
    }

    fn edge_policy_step(app: &mut App) {
        app.world_mut()
            .run_system_once(apply_mouse_cam_modes)
            .expect("edge policy applies");
    }

    fn camera_step(app: &mut App, cursor: Vec2) -> (f32, f32) {
        use kuluu_render::camera::ChaseCamera;
        app.world_mut()
            .resource_mut::<kuluu_render::mouse::MousePointer>()
            .cursor_pos = Some(cursor);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f64(1.0 / 30.0));
        app.world_mut()
            .run_system_once(kuluu_render::mouse::mouse_camera_system)
            .expect("mouse camera runs");
        let chase = app.world().resource::<ChaseCamera>();
        (chase.yaw, chase.pitch)
    }

    #[test]
    fn inverted_axes_and_every_mouse_or_view_mode_pan_and_drag_keeps_its_signs() {
        use kuluu_render::camera::{AxisSense, CameraAxes, ChaseCamera};
        use kuluu_render::mouse::MousePointer;
        let right = Vec2::new(1279.0, 360.0);
        let top = Vec2::new(640.0, 0.0);
        let deltas = |axes: CameraAxes| {
            let mut app = edge_integration_app(kuluu_render::Preset::Standard);
            edge_policy_step(&mut app);
            assert_eq!(
                *app.world().resource::<ScreenEdgePanning>(),
                ScreenEdgePanning {
                    enabled: true,
                    suppressed: false
                }
            );
            *app.world_mut().resource_mut::<CameraAxes>() = axes;
            let mut run = |cursor: Vec2| {
                let before = {
                    let chase = app.world().resource::<ChaseCamera>();
                    (chase.yaw, chase.pitch)
                };
                let after = camera_step(&mut app, cursor);
                (after.0 - before.0, after.1 - before.1)
            };
            (run(right), run(top))
        };
        let normal = deltas(CameraAxes {
            third_person_x: AxisSense::Normal,
            third_person_y: AxisSense::Normal,
            ..default()
        });
        assert!(normal.0 .0 < 0.0, "right edge turns chase yaw down");
        assert!(normal.1 .1 < 0.0, "top edge lowers the eye");
        for axes in [
            CameraAxes {
                third_person_x: AxisSense::Inverted,
                ..default()
            },
            CameraAxes {
                third_person_y: AxisSense::Inverted,
                ..default()
            },
            CameraAxes::default(),
        ] {
            let inverted = deltas(axes);
            assert_eq!(inverted, normal, "{axes:?}");
        }
        for (control, view) in [(1, 0), (0, 1), (1, 1)] {
            let mut app = edge_integration_app(kuluu_render::Preset::Standard);
            {
                let mut values = app.world_mut().resource_mut::<ConfigFieldValues>();
                values.set(MOUSE_CONTROL, control);
                values.set(CAMERA_VIEW, view);
            }
            edge_policy_step(&mut app);
            assert!(!app.world().resource::<ScreenEdgePanning>().suppressed);
            let before = app.world().resource::<ChaseCamera>().yaw;
            let after = camera_step(&mut app, right).0;
            assert!(after < before, "control {control}, view {view} pans");
        }
        // Drag keeps the third-person axis signs under inversion.
        let drag = |axes: CameraAxes| {
            let mut app = edge_integration_app(kuluu_render::Preset::Standard);
            *app.world_mut().resource_mut::<CameraAxes>() = axes;
            let mut pointer = MousePointer {
                right: true,
                right_dragged: true,
                cursor_pos: Some(Vec2::new(500.0, 300.0)),
                ..default()
            };
            pointer.right_track.press_pos = Some(Vec2::new(400.0, 300.0));
            *app.world_mut().resource_mut::<MousePointer>() = pointer;
            let before = app.world().resource::<ChaseCamera>().yaw;
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / 30.0));
            app.world_mut()
                .run_system_once(kuluu_render::mouse::mouse_camera_system)
                .expect("mouse camera runs");
            app.world().resource::<ChaseCamera>().yaw - before
        };
        let normal = drag(CameraAxes {
            third_person_x: AxisSense::Normal,
            third_person_y: AxisSense::Normal,
            ..default()
        });
        let inverted = drag(CameraAxes::default());
        assert!(normal > 0.0);
        assert!(inverted < 0.0);
        assert!((normal + inverted).abs() < 1e-5);
    }
}
