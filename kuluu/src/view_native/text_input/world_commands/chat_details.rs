//! The chat mode selector's detail column.

use super::*;

#[derive(SystemParam)]
pub(super) struct ChatDetailSources<'w> {
    pub(super) preference: Option<Res<'w, UnityChatPreference>>,
    pub(super) names: Option<Res<'w, UnityNames>>,
    pub(super) details: Option<ResMut<'w, ChatModeDetails>>,
    pub(super) tells: Option<Res<'w, RecentTells>>,
}

impl ChatDetailSources<'_> {
    pub(super) fn clear(mut self) {
        self.write(ChatModeDetails::default());
    }

    pub(super) fn write(&mut self, next: ChatModeDetails) {
        if let Some(details) = self.details.as_mut() {
            details.set_if_neq(next);
        }
    }
}

/// The selector's detail column, from the recorded reference selector:
/// each equipped shell's pearl and name, the Unity name dimmed while the
/// Unity chat setting is Inactive, and the Tell recipient. With the chat
/// bypass on, the shell rows show the self nation label and no pearl.
pub(super) fn chat_details(
    source: &SelfChatAvailability,
    available: [bool; 3],
    preference: Option<bool>,
    names: Option<&UnityNames>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    tell: Option<(String, ChatDetailTint)>,
) -> ChatModeDetails {
    let detail = |text: &str, tint, pearl| ChatModeDetail {
        text: text.into(),
        tint,
        pearl,
    };
    let entity = |id: u32| {
        snapshot.and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
    };
    let mut details = Vec::new();
    let bypass = source.linkshell_bypass() == Some(true);
    let nation = snapshot
        .and_then(|snapshot| snapshot.self_char_id)
        .and_then(entity)
        .map(|entity| entity.char_flags.allegiance);
    for (slot, mode) in [WorldChatMode::Linkshell1, WorldChatMode::Linkshell2]
        .into_iter()
        .enumerate()
    {
        let row = if bypass {
            detail(bypass_label(nation), chat_detail_tint::LINKSHELL, None)
        } else if !available[slot] {
            detail("No Linkshell", chat_detail_tint::NAME, None)
        } else {
            let Some(name) = source.linkshell_name(slot).filter(|name| !name.is_empty()) else {
                continue;
            };
            let pearl = source.linkshell_colour(slot).map(pearl_colour);
            detail(name, chat_detail_tint::LINKSHELL, pearl)
        };
        details.push((mode, row));
    }
    let affiliation = source.unity_affiliation().filter(|_| available[2]);
    let unity = match affiliation {
        Some(affiliation) if affiliation != 0 => {
            names.and_then(|names| names.name(affiliation)).map(|name| {
                let active = preference != Some(false);
                let tint = if active {
                    chat_detail_tint::NAME
                } else {
                    chat_detail_tint::UNITY_INACTIVE
                };
                detail(name, tint, None)
            })
        }
        _ => Some(detail(
            names.and_then(|names| names.name(0)).unwrap_or("No Unity"),
            chat_detail_tint::NO_UNITY,
            None,
        )),
    };
    details.extend(unity.map(|row| (WorldChatMode::Unity, row)));
    details.extend(tell.map(|(name, tint)| (WorldChatMode::Tell, detail(&name, tint, None))));
    ChatModeDetails(details)
}

/// The shell rows' label while the chat bypass is on: the self nation from
/// s2c 0x037, or twelve hyphens for any other value.
pub(super) fn bypass_label(nation: Option<u8>) -> &'static str {
    match nation {
        Some(2) => "San d'Oria",
        Some(3) => "Bastok",
        Some(4) => "Windurst",
        _ => "------------",
    }
}
