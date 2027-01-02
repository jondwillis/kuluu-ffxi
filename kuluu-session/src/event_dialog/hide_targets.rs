//! Which actors the event hide opcode 0x4E can reach.

use ffxi_dat::event_dat::EventDat;

use super::ResolvedCue;
use crate::state::{CutsceneActor, CutsceneCue};

/// A server id with a zero high byte names a player character.
const ZONE_ACTOR_MASK: u32 = 0xFF00_0000;

/// Drops each hide or show cue for a zone actor that takes no part in the event. The reference
/// reads the event hide bit of participants only, so such an actor stays as the server and the
/// mode word leave it (docs/charts/npc-event-opcodes-stepped-over.md, "Which actors 0x4E hides").
pub(super) fn retain_participant_hides(
    cues: &mut Vec<ResolvedCue>,
    dat: Option<&EventDat>,
    event_id: u16,
    unique_no: u32,
) {
    let hidden = |cue: &ResolvedCue| match cue {
        ResolvedCue::Scene(CutsceneCue::ActorHide {
            target: CutsceneActor::Entity { server_id },
            ..
        }) if server_id & ZONE_ACTOR_MASK != 0 && *server_id != unique_no => Some(*server_id),
        _ => None,
    };
    if !cues.iter().any(|cue| hidden(cue).is_some()) {
        return;
    }
    let Some(dat) = dat else {
        return;
    };
    let participants = dat.actors_with_event(event_id);
    cues.retain(|cue| hidden(cue).is_none_or(|id| participants.contains(&id)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::event_dat::{EventBlock, EVENT_ID_WILDCARD};

    const EVENT: u16 = 257;
    const OWNER: u32 = 0x010F_200A;
    const LISTED: u32 = 0x010F_2026;
    const WILDCARD: u32 = 0x010F_2040;
    const ABSENT: u32 = 0x010F_2032;
    const PLAYER: u32 = 21_828;

    fn hide(server_id: u32, hide: bool) -> ResolvedCue {
        ResolvedCue::Scene(CutsceneCue::ActorHide {
            target: CutsceneActor::Entity { server_id },
            hide,
        })
    }

    fn block(actor: u32, event_id: u16) -> EventBlock {
        EventBlock {
            actor,
            event_ids: vec![event_id],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![0],
        }
    }

    #[test]
    fn a_hide_reaches_participants_and_player_characters_only() {
        let dat = EventDat {
            blocks: vec![
                block(LISTED, EVENT),
                block(WILDCARD, EVENT_ID_WILDCARD),
                block(ABSENT, EVENT + 1),
            ],
        };
        let own = ResolvedCue::Scene(CutsceneCue::ActorHide {
            target: CutsceneActor::LocalPlayer,
            hide: true,
        });
        let mut cues = vec![
            hide(OWNER, true),
            hide(ABSENT, true),
            hide(LISTED, true),
            hide(ABSENT, false),
            hide(WILDCARD, false),
            hide(PLAYER, true),
            own.clone(),
        ];
        retain_participant_hides(&mut cues, Some(&dat), EVENT, OWNER);
        assert_eq!(
            cues,
            [
                hide(OWNER, true),
                hide(LISTED, true),
                hide(WILDCARD, false),
                hide(PLAYER, true),
                own,
            ]
        );
    }
}
