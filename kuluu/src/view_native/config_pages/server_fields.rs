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
use kuluu_render::hud::config_page::{open_page, ConfigFieldEdited, ConfigKey, ConfigPageId};
use kuluu_render::input_mode::InputMode;
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange, StyleLockMode};

use crate::view_native::input::CommandTx;
use crate::view_native::style_lock::{StyleLockState, StyleLockWait};

pub(super) const CHARACTER_INFORMATION: ConfigKey = ConfigKey::new("character_information");
pub(super) const STYLE_LOCK: ConfigKey = ConfigKey::new("style_lock");
pub(super) const CHAT_FILTER_SAY: ConfigKey = ConfigKey::new("chat_filter_say");

/// Bit 0 of the 0x0DB filter word. The reference stored 1 in
/// `chars.chatfilters_1` after Say ON and 0 after Say Hold or OFF
/// (docs/config-client-local-paired-observations-20261128.json). The bits of
/// the other rows are unobserved and stay zero.
const SAY_FILTER_BIT: u32 = 1;

/// Sends the Say filter word when the Chat Filters page closes after Say
/// changed. ON is option 1; Hold and OFF send zero.
pub(super) fn dispatch_chat_filters(
    mut edits: MessageReader<ConfigFieldEdited>,
    mode: Res<InputMode>,
    cmd_tx: Option<Res<CommandTx>>,
    mut pending: Local<Option<bool>>,
) {
    for edit in edits.read().filter(|edit| edit.key == CHAT_FILTER_SAY) {
        *pending = Some(edit.value == 1);
    }
    if open_page(&mode) == Some(ConfigPageId::ChatFilters) {
        return;
    }
    let Some(say_on) = pending.take() else {
        return;
    };
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    let word = if say_on { SAY_FILTER_BIT } else { 0 };
    if let Err(e) = cmd_tx.0.try_send(AgentCommand::SetChatFilters { word }) {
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
