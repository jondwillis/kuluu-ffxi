//! Config fields whose effect is a request to the server: Misc. Character
//! Information and Misc. 3 Style Lock
//! (docs/config-field-consumer-trials-20261120.json).
//!
//! Character Information sends nothing on Enter. Leaving the page sends one
//! 0x0DC with the anonymous flag: raise for Hide, lower for Show. It is sent
//! even when the visit only reconfirmed the applied option. Style Lock sends
//! 0x053 on Enter: mode 4 for Static, 0 for Normal. A repeat inside the
//! style lock wait sends nothing. Both ride the slash-command requests, so
//! `/anon` and `/lockstyle` share their senders and state.

use bevy::prelude::*;
use kuluu_render::hud::config_page::{
    open_page, ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageId,
};
use kuluu_render::input_mode::InputMode;
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange, StyleLockMode};

use crate::view_native::input::CommandTx;
use crate::view_native::style_lock::{StyleLockState, StyleLockWait};

pub(super) const CHARACTER_INFORMATION: ConfigKey = ConfigKey::new("character_information");
pub(super) const STYLE_LOCK: ConfigKey = ConfigKey::new("style_lock");
/// The rows whose state the 0x0DB filter words carry, with their bit. Say is
/// bit 0 of `chatfilters_1`. The reference kept Yell, Assist J and Assist E in
/// `chatfilters_2` (ON at their initial state, 0x190000 together) and
/// stored them again with every send (artifacts/w46). The bits of the other
/// rows are unobserved and stay zero.
const LOW_ROWS: [(&str, u32); 1] = [("chat_filter_say", 1)];
const HIGH_ROWS: [(&str, u32); 3] = [
    ("chat_filter_yell", 0x1_0000),
    ("chat_filter_assist_j", 0x8_0000),
    ("chat_filter_assist_e", 0x10_0000),
];

/// The filter words for the current row states. Only ON sets a bit; Hold and
/// OFF clear it.
fn filter_words(values: &ConfigFieldValues) -> (u32, u32) {
    let word = |rows: &[(&'static str, u32)]| {
        rows.iter()
            .filter(|(key, _)| values.get(ConfigKey::new(key)) == 1)
            .fold(0, |word, (_, bit)| word | bit)
    };
    (word(&LOW_ROWS), word(&HIGH_ROWS))
}

/// Sends the filter state when the Chat Filters page closes after a filter
/// row the packet carries changed.
pub(super) fn dispatch_chat_filters(
    mut edits: MessageReader<ConfigFieldEdited>,
    mode: Res<InputMode>,
    values: Res<ConfigFieldValues>,
    cmd_tx: Option<Res<CommandTx>>,
    mut pending: Local<bool>,
) {
    for edit in edits.read() {
        if LOW_ROWS
            .iter()
            .chain(&HIGH_ROWS)
            .any(|(key, _)| edit.key == ConfigKey::new(key))
        {
            *pending = true;
        }
    }
    if open_page(&mode) == Some(ConfigPageId::ChatFilters) || !std::mem::take(&mut *pending) {
        return;
    }
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    let (low, high) = filter_words(&values);
    if let Err(e) = cmd_tx
        .0
        .try_send(AgentCommand::SetChatFilters { low, high })
    {
        tracing::warn!(error = %e, "Config: chat filter request dropped");
    }
}

/// The Character Information option confirmed during the open Misc. visit.
#[derive(Debug, Default)]
pub(super) struct PendingCharacterInformation(Option<bool>);

/// Sends the committed Character Information at the page-exit edge. Hide is
/// option 1.
pub(super) fn dispatch_character_information(
    mut edits: MessageReader<ConfigFieldEdited>,
    mode: Res<InputMode>,
    cmd_tx: Option<Res<CommandTx>>,
    mut pending: Local<PendingCharacterInformation>,
) {
    for edit in edits.read() {
        if edit.key == CHARACTER_INFORMATION {
            pending.0 = Some(edit.value == 1);
        }
    }
    if open_page(&mode) == Some(ConfigPageId::Misc) {
        return;
    }
    let Some(hide) = pending.0.take() else {
        return;
    };
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    let change = if hide {
        FlagChange::Raise
    } else {
        FlagChange::Lower
    };
    if let Err(e) = cmd_tx.0.try_send(AgentCommand::SetConfigFlag {
        flag: ConfigFlag::Anonymous,
        change,
    }) {
        tracing::warn!(error = %e, "Config: character information request dropped");
    }
}

/// Sends Style Lock on confirmation. Static is option 1. A request inside the
/// wait that follows a change is dropped without a line; the page then shows
/// the lock the client still holds.
pub(super) fn dispatch_style_lock(
    mut edits: MessageReader<ConfigFieldEdited>,
    cmd_tx: Option<Res<CommandTx>>,
    state: Option<ResMut<StyleLockState>>,
    mut wait: Option<ResMut<StyleLockWait>>,
    time: Option<Res<Time<Real>>>,
) {
    let (Some(cmd_tx), Some(mut state)) = (cmd_tx, state) else {
        edits.clear();
        return;
    };
    for edit in edits.read().filter(|edit| edit.key == STYLE_LOCK) {
        let mode = if edit.value == 1 {
            StyleLockMode::On
        } else {
            StyleLockMode::Off
        };
        let admitted = match (wait.as_deref_mut(), time.as_deref()) {
            (Some(wait), Some(time)) => wait.admit(mode, time.elapsed()),
            _ => true,
        };
        if !admitted {
            continue;
        }
        state.note_sent(mode);
        if let Err(e) = cmd_tx.0.try_send(AgentCommand::StyleLock { mode }) {
            tracing::warn!(error = %e, "Config: style lock request dropped");
        }
    }
}

/// The Style Lock option the client holds, when it knows the lock.
pub(super) fn style_lock_value(state: Option<&StyleLockState>) -> Option<u16> {
    state?.on().map(u16::from)
}
