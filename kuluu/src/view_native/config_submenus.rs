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
//! | Log Window 1 and 2 switches | [`ConfigStore`](crate::config_store::ConfigStore) only; the chat log does not filter by window yet |
//! | Font Colors levels | `ConfigStore`, applied to [`ChatPalette`] for the chat channels Kuluu has; the For Self, For Others and System colours are stored only |
//! | Windows > Timestamp | `SceneState::chat_timestamp`, shared with `/timestamp` |
//!
//! Omitting this plugin leaves the Windows, Log and Font Colors rows inert.

use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::hud::chat_panel::ChatPalette;
use kuluu_render::hud::config_page::{
    ConfigFieldEdited, ConfigFieldValues, ConfigPagePresenterSet,
};
use kuluu_render::hud::config_submenu::{
    all_rows, level_color, open_list, ConfigListCursors, ConfigSubmenuPresenterPlugin, ListOutcome,
};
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
            .add_systems(
                Update,
                (
                    config_list_input_system
                        .after(handle_input_system)
                        .before(text_input_system)
                        .before(ConfigPagePresenterSet),
                    sync_chat_palette.after(ConfigPagePresenterSet),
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

/// Owns every key while a list is open. Held keys repeat at the system rate.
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

/// Recolours the chat channels whose Font Colors row differs from its
/// initial colour. The others keep the chat log's own colour exactly.
fn sync_chat_palette(values: Res<ConfigFieldValues>, mut palette: ResMut<ChatPalette>) {
    if !values.is_changed() {
        return;
    }
    let want = ChatPalette(
        all_rows()
            .filter_map(|row| {
                let channel = row.channel?;
                let levels = row.color.map(|key| values.get(key));
                (levels != row.initial).then(|| (channel, level_color(levels)))
            })
            .collect(),
    );
    palette.set_if_neq(want);
}

#[cfg(test)]
mod tests;
