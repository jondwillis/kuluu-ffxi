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
use kuluu_render::chat_filter::ChatFilterPolicy;
use kuluu_render::hud::config_page::{open_page, ConfigFieldEdited, ConfigKey, ConfigPageId};
use kuluu_render::input_mode::InputMode;
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange, StyleLockMode};

use crate::view_native::input::CommandTx;
use crate::view_native::style_lock::{StyleLockState, StyleLockWait};

pub(super) const CHARACTER_INFORMATION: ConfigKey = ConfigKey::new("character_information");
pub(super) const STYLE_LOCK: ConfigKey = ConfigKey::new("style_lock");
use kuluu_render::chat_filter::{SYSTEM_LEVEL_MASK, SYSTEM_LEVEL_SHIFT};

fn filter_rows() -> &'static [kuluu_render::hud::config_page::ListRow] {
    ConfigPageId::ChatFilters
        .list()
        .expect("Chat Filters is a list")
        .rows
}

fn filter_words(
    values: &std::collections::BTreeMap<ConfigKey, u16>,
    edits: &std::collections::BTreeMap<ConfigKey, u16>,
    mut words: [u32; 2],
) -> [u32; 2] {
    let mut system = 0u8;
    for row in filter_rows() {
        let value = edits
            .get(&row.key)
            .copied()
            .or_else(|| values.get(&row.key).copied())
            .unwrap_or(row.initial);
        for (word, mask) in words.iter_mut().zip(row.filter_mask) {
            if value == 1 {
                *word |= mask;
            } else {
                *word &= !mask;
            }
        }
        if row.system_level != 0 {
            system = system.max(if value == 1 { row.system_level } else { 0 });
        }
    }
    words[0] = words[0] & !SYSTEM_LEVEL_MASK | u32::from(system) << SYSTEM_LEVEL_SHIFT;
    words
}

/// Hold is local. A clear server bit preserves a locally held row on login.
pub(super) fn restore_chat_filters(
    values: &mut std::collections::BTreeMap<ConfigKey, u16>,
    words: [u32; 2],
) {
    let system = kuluu_render::chat_filter::system_level(words);
    for row in filter_rows().iter().filter(|r| r.system_level != 0) {
        values.insert(row.key, u16::from(system >= row.system_level));
    }
    for row in filter_rows().iter().filter(|r| r.filter_mask != [0, 0]) {
        let enabled = words
            .iter()
            .zip(row.filter_mask)
            .any(|(word, mask)| word & mask != 0);
        let value = values.entry(row.key).or_insert(row.initial);
        if enabled {
            *value = 1;
        } else if *value != 2 || !row.states.admits(*value) {
            *value = 0;
        }
    }
}

#[derive(Default)]
pub(super) struct PendingFilterEdits {
    character: Option<(u32, u64)>,
    values: std::collections::BTreeMap<ConfigKey, u16>,
}

/// Sends the filter state when the Chat Filters page closes after a filter
/// row the packet carries changed.
pub(super) fn dispatch_chat_filters(
    mut edits: MessageReader<ConfigFieldEdited>,
    mode: Res<InputMode>,
    scene: Res<kuluu_render::snapshot::SceneState>,
    cmd_tx: Option<Res<CommandTx>>,
    mut pending: Local<PendingFilterEdits>,
    mut store: ResMut<super::ConfigStoreRes>,
    mut policy: Option<ResMut<ChatFilterPolicy>>,
) {
    let character = scene
        .snapshot
        .self_char_id
        .map(|id| (id, scene.snapshot.zone_generation));
    if pending.character != character {
        pending.values.clear();
        pending.character = character;
    }
    for edit in edits.read() {
        if character.is_some()
            && filter_rows()
                .iter()
                .any(|row| row.key == edit.key && row.in_filter_words())
        {
            pending.values.insert(edit.key, edit.value);
        }
    }
    if pending.values.is_empty() || open_page(&mode) == Some(ConfigPageId::ChatFilters) {
        return;
    }
    let (Some(cmd_tx), Some(received)) = (cmd_tx, scene.snapshot.chat_filter_words) else {
        return;
    };
    let [low, high] = filter_words(&store.values, &pending.values, received);
    match cmd_tx
        .0
        .try_send(AgentCommand::SetChatFilters { low, high })
    {
        Ok(()) => {
            store.values.append(&mut pending.values);
            publish_words(policy.as_deref_mut(), [low, high]);
        }
        Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {}
        Err(e) => {
            pending.values.clear();
            tracing::warn!(error = %e, "Config: chat filter request dropped");
        }
    }
}

/// Sends the filter words at once after a slash filter switch, with the
/// switch's row changed. The reference changed only that row's bit
/// (kuluu-next-1yjl.20.1).
pub(super) fn dispatch_filter_switches(
    mut switched: MessageReader<crate::view_native::client_options::ChatFilterSwitched>,
    scene: Res<kuluu_render::snapshot::SceneState>,
    cmd_tx: Option<Res<CommandTx>>,
    mut store: ResMut<super::ConfigStoreRes>,
    mut policy: Option<ResMut<ChatFilterPolicy>>,
) {
    for change in switched.read() {
        let (Some(cmd_tx), Some(received)) = (&cmd_tx, scene.snapshot.chat_filter_words) else {
            continue;
        };
        let edit = std::collections::BTreeMap::from([(change.key, u16::from(change.enabled))]);
        let [low, high] = filter_words(&store.values, &edit, received);
        match cmd_tx
            .0
            .try_send(AgentCommand::SetChatFilters { low, high })
        {
            Ok(()) => {
                store.values.insert(change.key, u16::from(change.enabled));
                publish_words(policy.as_deref_mut(), [low, high]);
            }
            Err(e) => tracing::warn!(error = %e, "slash chat filter request dropped"),
        }
    }
}

fn publish_words(policy: Option<&mut ChatFilterPolicy>, words: [u32; 2]) {
    if let Some(policy) = policy {
        policy.words = Some(words);
    }
}

/// Publishes the words the server reports, and clears the policy when the
/// session or character no longer has any. The sent words replace them
/// through the two dispatch systems.
pub(super) fn follow_server_chat_filter_words(
    scene: Res<kuluu_render::snapshot::SceneState>,
    mut policy: ResMut<ChatFilterPolicy>,
    mut seen: Local<Option<Option<[u32; 2]>>>,
) {
    let words = scene.snapshot.chat_filter_words;
    if *seen == Some(words) {
        return;
    }
    *seen = Some(words);
    policy.words = words;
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
