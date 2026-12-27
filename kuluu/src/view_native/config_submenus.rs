//! Config submenus on the host: list input, and the binding of the Font
//! Colors rows to the chat palette.
//!
//! `hud::config_submenu` draws the submenus' list pages and holds their
//! cursor model; the generic menu navigates the submenus themselves. This
//! plugin claims the keys while a list is open. List edits are
//! [`ConfigFieldEdited`] messages, so [`super::config_pages`] stores them per
//! character like page fields:
//!
//! | Rows | Owner |
//! | --- | --- |
//! | Log Window 1 and 2 switches | [`ConfigStore`](crate::config_store::ConfigStore), applied to the routes of [`ChatLogSettings`] when the player leaves the list page |
//! | Windows > Window 1 and Window 2 fields | `ConfigStore`, applied to the windows of [`ChatLogSettings`] |
//! | Font Colors levels | `ConfigStore`, applied to [`ChatPalette`] for the channels each row lists: chat channels, and game messages by log mode. Battle lines have no message class yet, so most For Self and For Others colours are stored only |
//! | Windows > Timestamp | `SceneState::chat_timestamp`, shared with `/timestamp` |
//! | Windows > Multi-window | the graphics settings' chat layout |
//! | Windows > Window Type, Window Effect | `ConfigStore` only |
//!
//! Omitting this plugin leaves the Windows, Log and Font Colors rows inert
//! and the chat log on its built-in settings.

use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::hud::chat_log_settings::{ChatLogSettings, LogRoute, LogWindowSettings};
use kuluu_render::hud::chat_panel::{apply_chat_layout, ChatPalette};
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{
    ConfigFieldEdited, ConfigFieldValues, ConfigPagePresenterSet,
};
use kuluu_render::hud::config_submenu::RowGroupExt;
use kuluu_render::hud::config_submenu::{
    all_rows, open_list, unclamped_level_color, ConfigListCursors, ConfigListId,
    ConfigSubmenuPresenterPlugin, ListOutcome, LogWindow, RowGroup, LOG_WINDOW_KEYS,
};
use kuluu_render::hud_settings::ChatLayout;
use kuluu_render::input_mode::InputMode;
use kuluu_render::snapshot::ChatTimestamp;
use kuluu_render::Bindings;

use super::config_pages::page_key;
use super::input::handle_input_system;
use super::text_input::{text_input_system, KeyEventStreams, WorldKeyClaims};
use super::AppPhase;

pub struct ConfigSubmenusPlugin;

impl Plugin for ConfigSubmenusPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ConfigSubmenuPresenterPlugin::new(OnEnter(AppPhase::InGame)))
            .add_message::<ConfigFieldEdited>()
            .init_resource::<ChatPalette>()
            .init_resource::<ChatLogSettings>()
            .add_systems(
                Update,
                (
                    config_list_input_system
                        .after(handle_input_system)
                        .before(text_input_system)
                        .before(ConfigPagePresenterSet),
                    sync_chat_palette.after(ConfigPagePresenterSet),
                    sync_chat_log
                        .after(ConfigPagePresenterSet)
                        .before(apply_chat_layout),
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// The Timestamp field's value for a `/timestamp` state: its option position.
pub(super) fn timestamp_value(mode: ChatTimestamp) -> u16 {
    match mode {
        ChatTimestamp::Minutes => 0,
        ChatTimestamp::Seconds => 1,
        ChatTimestamp::Off => 2,
    }
}

pub(super) fn timestamp_from_value(value: u16) -> ChatTimestamp {
    match value {
        0 => ChatTimestamp::Minutes,
        1 => ChatTimestamp::Seconds,
        _ => ChatTimestamp::Off,
    }
}

/// The Multi-window field's value for a chat layout: its option position.
/// Kuluu's own Tabbed layout reads as OFF.
pub(super) fn multi_window_value(layout: ChatLayout) -> u16 {
    match layout {
        ChatLayout::Vertical => 0,
        ChatLayout::SideBySide => 1,
        ChatLayout::Unified | ChatLayout::Tabbed => 2,
    }
}

pub(super) fn multi_window_layout(value: u16) -> ChatLayout {
    match value {
        0 => ChatLayout::Vertical,
        1 => ChatLayout::SideBySide,
        _ => ChatLayout::Unified,
    }
}

/// The chat log settings the Windows and Log fields give. A window shows a
/// chat channel or game-message mode when the row that lists it is ON for
/// that window. Lines with no row stay in Window 1 under every setting.
pub(super) fn chat_log_settings(values: &ConfigFieldValues) -> ChatLogSettings {
    let on = |key| values.get(key) == 1;
    ChatLogSettings {
        windows: LogWindow::ALL.map(|window| {
            let keys = LOG_WINDOW_KEYS[window.index()];
            LogWindowSettings {
                reactive: on(keys.reactive),
                max_lines: values.get(keys.max_lines),
                min_lines: values.get(keys.min_lines),
                width_level: values.get(keys.width),
                resize_level: values.get(keys.resize_time),
            }
        }),
        routes: LogWindow::ALL.map(|window| {
            let shown = |group: RowGroup| {
                group
                    .rows()
                    .iter()
                    .filter(move |row| on(row.log[window.index()]))
            };
            let routed: Vec<_> = RowGroup::ALL
                .into_iter()
                .flat_map(shown)
                .flat_map(|row| row.channels.iter().copied())
                .collect();
            LogRoute::new(
                |channel| routed.contains(&channel),
                window == LogWindow::One,
            )
        }),
    }
}

/// Applies the Windows and Log fields to the chat log, also while Config is
/// open. An open Log list holds its route switches until the player leaves
/// that page: the reference redrew the changed window on Left, Right or
/// Escape, not at the toggle
/// (docs/party-commands-and-log-reroute-paired-observations-implement-0e8f-w76-20261224.json).
fn sync_chat_log(
    values: Res<ConfigFieldValues>,
    mode: Res<InputMode>,
    mut log_page: Local<Option<ConfigListId>>,
    mut log: ResMut<ChatLogSettings>,
) {
    let open = open_list(&mode).filter(|list| matches!(list, ConfigListId::Log(..)));
    let turned = *log_page != open;
    if !turned && !values.is_changed() {
        return;
    }
    *log_page = open;
    let mut want = chat_log_settings(&values);
    if open.is_some() && !turned {
        want.routes = log.routes;
    }
    log.set_if_neq(want);
}

/// Owns every key while a list is open. Held keys repeat as
/// [`MenuKeyRepeatPlugin`](super::text_input::MenuKeyRepeatPlugin) sends them.
fn config_list_input_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut cursors: ResMut<ConfigListCursors>,
    mut values: ResMut<ConfigFieldValues>,
    mut claims: ResMut<WorldKeyClaims>,
    mut edits: MessageWriter<ConfigFieldEdited>,
) {
    let pad: Vec<_> = events.pad.read().map(|e| e.0.clone()).collect();
    let presses: Vec<_> = events
        .keyboard
        .read()
        .chain(pad.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    for key in presses {
        let Some(list) = open_list(&mode) else {
            return;
        };
        claims.claim(&key);
        let Some(page_key) = page_key(&bindings, &key) else {
            continue;
        };
        let outcome = cursors.press(list, &values, page_key);
        let (list_edits, close) = match outcome {
            ListOutcome::Stay => continue,
            ListOutcome::Edits(list_edits) => (list_edits, false),
            ListOutcome::EditsThenClose(list_edits) => (list_edits, true),
            ListOutcome::Close => (Vec::new(), true),
            ListOutcome::Replace(kind) => {
                if let InputMode::Menu(stack) = &mut *mode {
                    if let Some(level) = stack.current_mut() {
                        level.kind = kind;
                    }
                }
                continue;
            }
        };
        for edit in list_edits {
            // Later keys this frame see the new value.
            values.set(edit.key, edit.value);
            edits.write(edit);
        }
        if close {
            if let InputMode::Menu(stack) = &mut *mode {
                stack.pop();
            }
        }
    }
}

/// Recolours the channels of each Font Colors row that differs from its
/// initial colour. The others keep the chat log's own colour exactly.
fn sync_chat_palette(values: Res<ConfigFieldValues>, mut palette: ResMut<ChatPalette>) {
    if !values.is_changed() {
        return;
    }
    let want = ChatPalette(
        all_rows()
            .flat_map(|row| {
                let levels = row.color.map(|key| values.get(key));
                let edited = levels != row.initial;
                row.channels
                    .iter()
                    .filter(move |_| edited)
                    .map(move |channel| (*channel, unclamped_level_color(levels)))
            })
            .collect(),
    );
    palette.set_if_neq(want);
}

#[cfg(test)]
mod tests;
